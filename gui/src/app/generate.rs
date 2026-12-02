//! Generating the toolpath in the background and running the checks.
use super::*;

impl App {
    /// True while the toolpath on hand does not match the drawing yet (a change waits, or the new toolpath is being worked out).
    pub fn gen_stale(&self) -> bool { self.tp.gen_stale() }

    /// While a newer toolpath is on its way: the operations of the one on screen that the changes since have made out of date (indices
    /// into the project it was made from, like `Move::op`). `None` when the toolpath on screen is current.
    pub fn stale_ops(&mut self) -> Option<std::collections::BTreeSet<usize>> { self.tp.stale_ops(&self.doc) }

    /// Starts working out the toolpath on a worker thread, so the window keeps answering while a big job is generated.
    /// If an older job is still running, sets its cancellation flag and starts the newer request at once.
    pub fn start_generation(&mut self) {
        // Scene hook (`PUTIACNC_STALE_DEMO`): once the first toolpath is in, keep the next generation stalled so the updating state stays visible.
        if self.scenes.stale_demo.is_some() && self.tp.state.output.is_some() { return; }
        if let Some(cancel) = self.tp.jobs.gen_cancel.take() { cancel.cancel(); }
        self.tp.state.gen_pending = false;
        let units = if self.ui.imperial { Units::Imperial } else { Units::Metric };
        let data = std::sync::Arc::new(self.doc.project.data.clone());
        self.tp.state.gen_from = Some(std::sync::Arc::clone(&data));
        let cache = self.tp.state.gen_cache.clone();
        let cancel = putiacnc_core::toolpath::Cancel::new();
        let worker_cancel = cancel.clone();
        self.tp.jobs.gen_job = Some(crate::jobs::Job::spawn(&self.ctx, "toolpath", move || {
            let t = std::time::Instant::now();
            let r = putiacnc_core::pieces::generate_parts_cached(&data, units, &cache, &worker_cancel);
            (r, t.elapsed().as_secs_f64() * 1000.0)
        }));
        self.tp.jobs.gen_cancel = Some(cancel);
        self.tp.jobs.gen_started = Some(std::time::Instant::now());
    }

    /// Picks up a finished toolpath; true while one is still being worked out.
    pub fn poll_generation(&mut self) -> bool {
        let Some(job) = &self.tp.jobs.gen_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((Ok(parts), ms)) => {
                self.tp.jobs.gen_job = None; self.tp.jobs.gen_cancel = None; self.tp.jobs.gen_started = None;
                self.apply_generated(Ok(parts), ms);
                false
            }
            crate::jobs::Poll::Ready((Err(putiacnc_core::toolpath::GenError::Failed(e)), ms)) => {
                self.tp.jobs.gen_job = None; self.tp.jobs.gen_cancel = None; self.tp.jobs.gen_started = None;
                self.apply_generated(Err(e), ms);
                false
            }
            crate::jobs::Poll::Ready((Err(putiacnc_core::toolpath::GenError::Cancelled), _)) => {
                self.tp.jobs.gen_job = None; self.tp.jobs.gen_cancel = None; self.tp.jobs.gen_started = None;
                false
            }
            crate::jobs::Poll::Running => true,
            crate::jobs::Poll::Lost => {
                // the worker stopped without an answer (a bug in the generator): say so instead of waiting for ever
                self.tp.jobs.gen_job = None; self.tp.jobs.gen_cancel = None; self.tp.jobs.gen_started = None;
                self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0);
                false
            }
        }
    }

    /// Blocks until the toolpath matches the drawing right now (tests only; production Save/Export never wait).
    #[cfg(test)]
    pub fn finish_generation(&mut self) {
        if self.tp.state.gen_pending {
            // a newer change is waiting: cancel any outdated worker and compute the latest synchronously
            if let Some(cancel) = self.tp.jobs.gen_cancel.take() { cancel.cancel(); }
            self.tp.jobs.gen_job = None;
            self.tp.jobs.gen_started = None;
            self.regenerate();
            return;
        }
        if let Some(job) = self.tp.jobs.gen_job.take() {
            self.tp.jobs.gen_cancel = None;
            self.tp.jobs.gen_started = None;
            match job.wait() {
                Some((Ok(parts), ms)) => self.apply_generated(Ok(parts), ms),
                Some((Err(putiacnc_core::toolpath::GenError::Failed(e)), ms)) => self.apply_generated(Err(e), ms),
                Some((Err(putiacnc_core::toolpath::GenError::Cancelled), _)) => self.regenerate(),
                None => self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0),
            }
        }
    }

    /// Works out the toolpath synchronously on the calling thread (tests only).
    #[cfg(test)]
    pub fn regenerate(&mut self) {
        self.bump_edit_ver();
        if let Some(cancel) = self.tp.jobs.gen_cancel.take() { cancel.cancel(); }
        self.tp.jobs.gen_job = None;
        self.tp.jobs.gen_started = None;
        self.tp.state.gen_pending = false;
        let units = if self.ui.imperial { Units::Imperial } else { Units::Metric };
        let data = std::sync::Arc::new(self.doc.project.data.clone());
        self.tp.state.gen_from = Some(std::sync::Arc::clone(&data));
        let t = std::time::Instant::now();
        let r = putiacnc_core::pieces::generate_parts_cached(&data, units, &self.tp.state.gen_cache, &putiacnc_core::toolpath::Cancel::never())
            .map_err(|e| match e { putiacnc_core::toolpath::GenError::Failed(s) => s, putiacnc_core::toolpath::GenError::Cancelled => String::new() });
        self.apply_generated(r, t.elapsed().as_secs_f64() * 1000.0);
    }

    pub(super) fn apply_generated(&mut self, r: Result<Vec<putiacnc_core::pieces::PartOutput>, String>, ms: f64) {
        self.tp.state.out_ver += 1;
        self.tp.state.pieces.clear();
        match r {
            Ok(parts) => {
                self.tp.state.out_from = self.tp.state.gen_from.take();
                if let Some(k) = self.scenes.stale_demo {
                    if let Some(o) = self.doc.project.data.ops.get_mut(k) { o.p.depth = (o.p.depth - 1.0).max(0.5); self.tp.state.gen_pending = true; self.bump_edit_ver(); }
                }
                let mut parts = parts.into_iter();
                self.tp.state.output = parts.next().map(|p| std::sync::Arc::new(p.out));
                self.tp.state.pieces = parts.filter_map(|p| p.piece.map(|job| PiecePart { job, output: std::sync::Arc::new(p.out) })).collect();
                self.tp.state.gen_error = None;
            }
            Err(e) => { self.tp.state.output = None; self.tp.state.out_from = None; self.tp.state.gen_error = Some(e); }
        }
        self.tp.state.gen_ms = ms;
        // the warnings are worked out beside the UI: they replay the whole program
        self.tp.state.checks.clear(); self.ui.check_sel = None;
        self.tp.jobs.checks_job = None;
        // a newer change is already waiting: its toolpath gets the checks, not this one
        if self.tp.state.gen_pending { return; }
        if let Some(o) = self.tp.state.output.as_ref().map(std::sync::Arc::clone) {
            let (data, ver) = (putiacnc_core::pieces::split(&self.doc.project.data).0, self.tp.state.out_ver);
            // each plug piece is checked on its own, in its own coordinates
            let pieces: Vec<(putiacnc_core::model::ProjectData, std::sync::Arc<putiacnc_core::toolpath::Output>)> = self.tp.state.pieces.iter().map(|p| (p.job.data.clone(), std::sync::Arc::clone(&p.output))).collect();
            let debug_checks = self.scenes.debug_checks;
            self.tp.jobs.checks_job = Some(crate::jobs::Job::spawn(&self.ctx, "checks", move || {
                let mut all: Vec<(usize, putiacnc_core::checks::Finding)> = putiacnc_core::checks::run(&data, &o).into_iter().map(|f| (0, f)).collect();
                if debug_checks { eprintln!("checks: {} findings, tool0 flute {:?}", all.len(), data.tools.first().map(|t| (t.flute, t.shank))); }
                for (i, (d, out)) in pieces.iter().enumerate() { all.extend(putiacnc_core::checks::run(d, out).into_iter().map(|f| (i + 1, f))); }
                (ver, all)
            }));
        }
    }

    /// Pick up finished warnings; true while they are still being worked out.
    pub fn poll_checks(&mut self) -> bool {
        let Some(job) = &self.tp.jobs.checks_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((v, f)) => {
                if v == self.tp.state.out_ver {
                    self.tp.state.clamp_hits = putiacnc_core::checks::clamp_hits(&f);
                    self.tp.state.checks.set(f);
                    self.tp.state.checks_ver = v;
                    self.tp.add_setting_warnings();
                }
                self.tp.jobs.checks_job = None;
                // Scene hook (`PUTIACNC_CHECK_SHOW`): press "Show in 3D" on this warning.
                if let Some(i) = self.scenes.check_show { if i < self.tp.state.checks.len() { crate::checkui::show_in_3d(&self.tp, &mut self.ui, i); } }
                false
            }
            crate::jobs::Poll::Running => true,
            // a check worker that dies loses only its warnings; the toolpath itself is still good, and a spurious
            // "could not be checked" banner would be worse than the silence. (Generation, above, does report.)
            crate::jobs::Poll::Lost => { self.tp.jobs.checks_job = None; false }
        }
    }

}
