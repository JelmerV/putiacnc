//! Background jobs with automatic UI wake-up.
//!
//! Every background worker in the GUI runs through `Job<T>`: the worker closure runs on a named
//! thread, sends its result on a channel, and wakes the egui window with `ctx.request_repaint()`
//! (even if the worker panics, via `WakeOnDrop`). The UI thread never needs a timed repaint loop
//! just to notice that a worker finished.
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// The most bytes of a thread name the kernel keeps (`PR_SET_NAME` is 16 bytes including the terminator).
pub const THREAD_NAME_MAX: usize = 15;

/// Outcome of a non-blocking poll on a running [`Job`].
pub enum Poll<T> {
    Ready(T),
    Running,
    /// The worker exited without producing a value (e.g. panicked or failed to start).
    Lost,
}

struct WakeOnDrop(egui::Context);
impl Drop for WakeOnDrop {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

/// One background task producing a single `T`, waking the window when done.
pub struct Job<T> {
    rx: Receiver<T>,
}

impl<T: Send + 'static> Job<T> {
    /// Starts `f` on a named worker thread and wakes `ctx` as soon as `f` finishes or unwinds.
    ///
    /// The name is truncated by Linux at 15 bytes (`PR_SET_NAME`), so callers must keep it short and static;
    /// a debug build asserts that it fits, so a dynamic `format!("gen-{}", …)` name fails loudly in development.
    pub fn spawn(ctx: &egui::Context, name: &str, f: impl FnOnce() -> T + Send + 'static) -> Self {
        debug_assert!(
            name.len() <= THREAD_NAME_MAX,
            "job thread name {name:?} is {} bytes; the kernel keeps 15",
            name.len()
        );
        let (tx, rx) = mpsc::channel();
        let wake = WakeOnDrop(ctx.clone());
        let body = move || {
            let _wake = wake;
            let val = f();
            let _ = tx.send(val);
        };
        // If the OS refuses the thread the receiver would only report `Poll::Lost`, exactly like a worker panic,
        // and nothing would say which of the two it was. Report it through the crash-report channel instead.
        if let Err(e) = std::thread::Builder::new()
            .name(name.to_string())
            .spawn(body)
        {
            crate::crash::record_worker_start_failure(name, &e);
        }
        Self { rx }
    }

    /// Non-blocking check for the job's result.
    pub fn poll(&self) -> Poll<T> {
        match self.rx.try_recv() {
            Ok(v) => Poll::Ready(v),
            Err(TryRecvError::Empty) => Poll::Running,
            Err(TryRecvError::Disconnected) => Poll::Lost,
        }
    }

    /// Blocks until the worker finishes (tests only; production UI never blocks on a background job).
    #[cfg(test)]
    pub fn wait(self) -> Option<T> {
        self.rx.recv().ok()
    }

    /// Blocks until the worker finishes and returns a job whose next `poll` gives its result (or `Lost`), so the caller's
    /// usual polling code applies it (tests only).
    #[cfg(test)]
    pub fn finished(self) -> Self {
        match self.rx.recv() {
            Ok(v) => {
                let (tx, job) = Self::pending();
                let _ = tx.send(v);
                job
            }
            Err(_) => Self::lost(),
        }
    }

    /// A job whose worker has already died (for tests).
    #[cfg(test)]
    pub fn lost() -> Self {
        let (tx, rx) = mpsc::channel();
        drop(tx);
        Self { rx }
    }

    /// A job controlled manually by the returned sender (for tests).
    #[cfg(test)]
    pub fn pending() -> (mpsc::Sender<T>, Self) {
        let (tx, rx) = mpsc::channel();
        (tx, Self { rx })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    #[test]
    fn job_delivers_result_and_wakes_context() {
        let ctx = egui::Context::default();
        let woke = Arc::new(AtomicBool::new(false));
        let woke2 = Arc::clone(&woke);
        ctx.set_request_repaint_callback(move |_| {
            woke2.store(true, Ordering::SeqCst);
        });
        let job = Job::spawn(&ctx, "test-ok", || 40 + 2);
        assert_eq!(job.wait(), Some(42));
        // WakeOnDrop runs immediately after tx.send; give it a moment to complete unwinding its stack frame.
        for _ in 0..50 {
            if woke.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(
            woke.load(Ordering::SeqCst),
            "worker must wake the egui context"
        );
    }

    #[test]
    fn lost_job_reports_lost_without_blocking() {
        let j = Job::<i32>::lost();
        assert!(matches!(j.poll(), Poll::Lost));
    }
}

#[cfg(test)]
mod spawn_failure_tests {
    /// Finding 1c: a refused spawn used to leave the receiver to report `Poll::Lost` with no diagnostic at all.
    /// The failure is now written through the crash-report channel, so the field report says which it was.
    #[test]
    fn a_refused_worker_thread_is_reported() {
        let dir = std::env::temp_dir().join(format!("putia-spawn-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let err = std::io::Error::other("Resource temporarily unavailable (os error 11)");
        let report = crate::crash::record_worker_start_failure_in(&dir, "toolpath", &err)
            .expect("a report is written");
        let text = std::fs::read_to_string(&report).unwrap();
        assert!(text.contains("toolpath"), "{text}");
        assert!(
            text.contains("could not start the \"toolpath\" worker thread"),
            "{text}"
        );
        assert!(text.contains("Resource temporarily unavailable"), "{text}");
        assert!(
            !dir.join("last-crash.txt").exists(),
            "a refused worker must not show the crash banner on the next start"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
