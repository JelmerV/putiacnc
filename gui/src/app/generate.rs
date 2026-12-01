//! Generating the toolpath in the background and running the checks.
use super::*;

impl App {
    /// True while the toolpath on hand does not match the drawing yet (a change waits, or the new toolpath is being worked out).
    pub fn gen_stale(&self) -> bool { self.tp.gen_stale() }

    /// While a newer toolpath is on its way: the operations of the one on screen that the changes since have made out of date (indices
    /// into the project it was made from, like `Move::op`). `None` when the toolpath on screen is current.
    pub fn stale_ops(&self) -> Option<std::collections::BTreeSet<usize>> { self.tp.stale_ops(&self.doc) }

    /// Starts working out the toolpath on a worker thread, so the window keeps answering while a big job is generated.
    /// Does nothing while one is already running: the change is picked up as soon as it finishes.
    pub fn start_generation(&mut self) {
        if self.tp.gen_job.is_some() { return; }
        // Scene hook (`PUTIACNC_STALE_DEMO`): once the first toolpath is in, keep the next generation stalled so the updating state stays visible.
        if self.scenes.stale_demo.is_some() && self.tp.output.is_some() { return; }
        self.tp.gen_pending = false;
        let units = if self.ui.imperial { Units::Imperial } else { Units::Metric };
        let data = std::sync::Arc::new(self.doc.project.data.clone());
        self.tp.gen_from = Some(std::sync::Arc::clone(&data));
        self.tp.gen_job = Some(crate::jobs::Job::spawn(&self.ctx, "toolpath", move || {
            let t = std::time::Instant::now();
            let r = putiacnc_core::pieces::generate_parts(&data, units);
            (r, t.elapsed().as_secs_f64() * 1000.0)
        }));
        self.tp.gen_started = Some(std::time::Instant::now());
    }

    /// Picks up a finished toolpath; true while one is still being worked out.
    pub fn poll_generation(&mut self) -> bool {
        let Some(job) = &self.tp.gen_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((r, ms)) => { self.tp.gen_job = None; self.tp.gen_started = None; self.apply_generated(r, ms); false }
            crate::jobs::Poll::Running => true,
            crate::jobs::Poll::Lost => {
                // the worker stopped without an answer (a bug in the generator): say so instead of waiting for ever
                self.tp.gen_job = None; self.tp.gen_started = None;
                self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0);
                false
            }
        }
    }

    /// Blocks until the toolpath matches the drawing right now (tests only; production Save/Export never wait).
    #[cfg(test)]
    pub fn finish_generation(&mut self) {
        if let Some(job) = self.tp.gen_job.take() {
            self.tp.gen_started = None;
            match job.wait() {
                Some((r, ms)) => self.apply_generated(r, ms),
                None => self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0),
            }
        }
        if self.tp.gen_pending { self.regenerate(); }
    }

    /// Works out the toolpath synchronously on the calling thread (tests only).
    #[cfg(test)]
    pub fn regenerate(&mut self) {
        self.bump_edit_ver();
        self.tp.gen_pending = false;
        self.tp.gen_from = Some(std::sync::Arc::new(self.doc.project.data.clone()));
        let units = if self.ui.imperial { Units::Imperial } else { Units::Metric };
        let t = std::time::Instant::now();
        let r = putiacnc_core::pieces::generate_parts(&self.doc.project.data, units);
        self.apply_generated(r, t.elapsed().as_secs_f64() * 1000.0);
    }

    pub(super) fn apply_generated(&mut self, r: Result<Vec<putiacnc_core::pieces::PartOutput>, String>, ms: f64) {
        self.tp.out_ver += 1;
        self.tp.pieces.clear();
        match r {
            Ok(parts) => {
                self.tp.out_from = self.tp.gen_from.take();
                if let Some(k) = self.scenes.stale_demo {
                    if let Some(o) = self.doc.project.data.ops.get_mut(k) { o.p.depth = (o.p.depth - 1.0).max(0.5); self.tp.gen_pending = true; self.bump_edit_ver(); }
                }
                let mut parts = parts.into_iter();
                self.tp.output = parts.next().map(|p| std::sync::Arc::new(p.out));
                self.tp.pieces = parts.filter_map(|p| p.piece.map(|job| PiecePart { job, output: std::sync::Arc::new(p.out) })).collect();
                self.tp.gen_error = None;
            }
            Err(e) => { self.tp.output = None; self.tp.out_from = None; self.tp.gen_error = Some(e); }
        }
        self.tp.gen_ms = ms;
        // the warnings are worked out beside the UI: they replay the whole program
        self.tp.checks.clear(); self.tp.check_parts.clear(); self.ui.check_sel = None;
        self.tp.checks_job = None;
        // a newer change is already waiting: its toolpath gets the checks, not this one
        if self.tp.gen_pending { return; }
        if let Some(o) = self.tp.output.as_ref().map(std::sync::Arc::clone) {
            let (data, ver) = (putiacnc_core::pieces::split(&self.doc.project.data).0, self.tp.out_ver);
            // each plug piece is checked on its own, in its own coordinates
            let pieces: Vec<(putiacnc_core::model::ProjectData, std::sync::Arc<putiacnc_core::toolpath::Output>)> = self.tp.pieces.iter().map(|p| (p.job.data.clone(), std::sync::Arc::clone(&p.output))).collect();
            let debug_checks = self.scenes.debug_checks;
            self.tp.checks_job = Some(crate::jobs::Job::spawn(&self.ctx, "checks", move || {
                let mut all: Vec<(usize, putiacnc_core::checks::Finding)> = putiacnc_core::checks::run(&data, &o).into_iter().map(|f| (0, f)).collect();
                if debug_checks { eprintln!("checks: {} findings, tool0 flute {:?}", all.len(), data.tools.first().map(|t| (t.flute, t.shank))); }
                for (i, (d, out)) in pieces.iter().enumerate() { all.extend(putiacnc_core::checks::run(d, out).into_iter().map(|f| (i + 1, f))); }
                (ver, all)
            }));
        }
    }

    /// Pick up finished warnings; true while they are still being worked out.
    pub fn poll_checks(&mut self) -> bool {
        let Some(job) = &self.tp.checks_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((v, f)) => {
                if v == self.tp.out_ver {
                    self.tp.clamp_hits = putiacnc_core::checks::clamp_hits(&f);
                    self.tp.check_parts = f.iter().map(|(p, _)| *p).collect();
                    self.tp.checks = f.into_iter().map(|(_, x)| x).collect();
                    self.tp.checks_ver = v;
                    self.tp.add_setting_warnings();
                }
                self.tp.checks_job = None;
                // Scene hook (`PUTIACNC_CHECK_SHOW`): press "Show in 3D" on this warning.
                if let Some(i) = self.scenes.check_show { if i < self.tp.checks.len() { crate::checkui::show_in_3d(&self.tp, &mut self.ui, i); } }
                false
            }
            crate::jobs::Poll::Running => true,
            crate::jobs::Poll::Lost => { self.tp.checks_job = None; false }
        }
    }

}
