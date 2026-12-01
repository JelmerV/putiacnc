//! Background jobs with automatic UI wake-up.
//!
//! Every background worker in the GUI runs through `Job<T>`: the worker closure runs on a named
//! thread, sends its result on a channel, and wakes the egui window with `ctx.request_repaint()`
//! (even if the worker panics, via `WakeOnDrop`). The UI thread never needs a timed repaint loop
//! just to notice that a worker finished.
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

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
    pub fn spawn(ctx: &egui::Context, name: &str, f: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let wake = WakeOnDrop(ctx.clone());
        let body = move || {
            let _wake = wake;
            let val = f();
            let _ = tx.send(val);
        };
        let _ = std::thread::Builder::new().name(name.to_string()).spawn(body);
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
        assert!(woke.load(Ordering::SeqCst), "worker must wake the egui context");
    }

    #[test]
    fn lost_job_reports_lost_without_blocking() {
        let j = Job::<i32>::lost();
        assert!(matches!(j.poll(), Poll::Lost));
    }
}
