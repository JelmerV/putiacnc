//! Generating the toolpath in the background and running the checks.
use super::*;

impl App {
    /// True while the toolpath on hand does not match the drawing yet (a change waits, or the new toolpath is being worked out).
    pub fn gen_stale(&self) -> bool { self.gen_pending || self.gen_job.is_some() }

    /// While a newer toolpath is on its way: the operations of the one on screen that the changes since have made out of date (indices
    /// into the project it was made from, like `Move::op`). `None` when the toolpath on screen is current.
    pub fn stale_ops(&self) -> Option<std::collections::BTreeSet<usize>> {
        let stale = self.gen_stale();
        if !stale || self.output.is_none() { return None; }
        let mut memo = self.stale_memo.borrow_mut();
        memo.get((self.out_ver, self.edit_ver, stale), || {
            let from = self.out_from.as_ref()?;
            Some(putiacnc_core::stale::stale_ops(from, &self.project.data))
        }).clone()
    }

    /// Starts working out the toolpath on a worker thread, so the window keeps answering while a big job is generated.
    /// Does nothing while one is already running: the change is picked up as soon as it finishes.
    pub fn start_generation(&mut self) {
        if self.gen_job.is_some() { return; }
        // PUTIACNC_STALE_DEMO=k (screenshots): once the first toolpath is in, operation k is changed and the next toolpath never starts,
        // so the picture shows the updating state
        if std::env::var_os("PUTIACNC_STALE_DEMO").is_some() && self.output.is_some() { return; }
        self.gen_pending = false;
        let units = if self.imperial { Units::Imperial } else { Units::Metric };
        let data = std::sync::Arc::new(self.project.data.clone());
        self.gen_from = Some(std::sync::Arc::clone(&data));
        self.gen_job = Some(crate::jobs::Job::spawn(&self.ctx, "toolpath", move || {
            let t = std::time::Instant::now();
            let r = putiacnc_core::pieces::generate_parts(&data, units);
            (r, t.elapsed().as_secs_f64() * 1000.0)
        }));
        self.gen_started = Some(std::time::Instant::now());
    }

    /// Picks up a finished toolpath; true while one is still being worked out.
    pub fn poll_generation(&mut self) -> bool {
        let Some(job) = &self.gen_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((r, ms)) => { self.gen_job = None; self.gen_started = None; self.apply_generated(r, ms); false }
            crate::jobs::Poll::Running => true,
            crate::jobs::Poll::Lost => {
                // the worker stopped without an answer (a bug in the generator): say so instead of waiting for ever
                self.gen_job = None; self.gen_started = None;
                self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0);
                false
            }
        }
    }

    /// Blocks until the toolpath matches the drawing right now (tests only; production Save/Export never wait).
    #[cfg(test)]
    pub fn finish_generation(&mut self) {
        if let Some(job) = self.gen_job.take() {
            self.gen_started = None;
            match job.wait() {
                Some((r, ms)) => self.apply_generated(r, ms),
                None => self.apply_generated(Err(putiacnc_core::i18n::tr("The toolpath could not be generated (internal error). Please report it with the project file.").into()), 0.0),
            }
        }
        if self.gen_pending { self.regenerate(); }
    }

    /// Works out the toolpath synchronously on the calling thread (tests only).
    #[cfg(test)]
    pub fn regenerate(&mut self) {
        self.gen_pending = false;
        self.gen_from = Some(std::sync::Arc::new(self.project.data.clone()));
        let units = if self.imperial { Units::Imperial } else { Units::Metric };
        let t = std::time::Instant::now();
        let r = putiacnc_core::pieces::generate_parts(&self.project.data, units);
        self.apply_generated(r, t.elapsed().as_secs_f64() * 1000.0);
    }

    pub(super) fn apply_generated(&mut self, r: Result<Vec<putiacnc_core::pieces::PartOutput>, String>, ms: f64) {
        self.out_ver += 1;
        self.pieces.clear();
        match r {
            Ok(parts) => {
                self.out_from = self.gen_from.take();
                if let Some(k) = std::env::var("PUTIACNC_STALE_DEMO").ok().and_then(|v| v.parse::<usize>().ok()) {
                    if let Some(o) = self.project.data.ops.get_mut(k) { o.p.depth = (o.p.depth - 1.0).max(0.5); self.gen_pending = true; }
                }
                let mut parts = parts.into_iter();
                self.output = parts.next().map(|p| std::sync::Arc::new(p.out));
                self.pieces = parts.filter_map(|p| p.piece.map(|job| PiecePart { job, output: std::sync::Arc::new(p.out) })).collect();
                self.gen_error = None;
            }
            Err(e) => { self.output = None; self.out_from = None; self.gen_error = Some(e); }
        }
        self.gen_ms = ms;
        // the warnings are worked out beside the UI: they replay the whole program
        self.checks.clear(); self.check_parts.clear(); self.check_sel = None;
        self.checks_job = None;
        // a newer change is already waiting: its toolpath gets the checks, not this one
        if self.gen_pending { return; }
        if let Some(o) = self.output.as_ref().map(std::sync::Arc::clone) {
            let (data, ver) = (putiacnc_core::pieces::split(&self.project.data).0, self.out_ver);
            // each plug piece is checked on its own, in its own coordinates
            let pieces: Vec<(putiacnc_core::model::ProjectData, std::sync::Arc<putiacnc_core::toolpath::Output>)> = self.pieces.iter().map(|p| (p.job.data.clone(), std::sync::Arc::clone(&p.output))).collect();
            self.checks_job = Some(crate::jobs::Job::spawn(&self.ctx, "checks", move || {
                let mut all: Vec<(usize, putiacnc_core::checks::Finding)> = putiacnc_core::checks::run(&data, &o).into_iter().map(|f| (0, f)).collect();
                if std::env::var_os("PUTIACNC_DEBUG_CHECKS").is_some() { eprintln!("checks: {} findings, tool0 flute {:?}", all.len(), data.tools.first().map(|t| (t.flute, t.shank))); }
                for (i, (d, out)) in pieces.iter().enumerate() { all.extend(putiacnc_core::checks::run(d, out).into_iter().map(|f| (i + 1, f))); }
                (ver, all)
            }));
        }
    }

    /// The generator's own warnings ("⚠ ..." notes: depth beyond the stock, shapes beyond the stock, a stock larger than the machine, limits
    /// held to) join the toolpath warnings, so there is one list. A note that says what a toolpath check already says is left out.
    pub fn add_setting_warnings(&mut self) {
        let Some(out) = &self.output else { return };
        let notes: Vec<String> = out.notes.iter().filter_map(|n| n.strip_prefix("⚠ ")).map(|n| n.to_string()).collect();
        for n in notes {
            // "Op 3: ..." names the operation
            let op = n.strip_prefix("Op ").and_then(|r| r.split(':').next()).and_then(|k| k.trim().parse::<usize>().ok()).and_then(|k| k.checked_sub(1));
            // the generator's own note for this, in the language in use (the text after the operation's name)
            let deep = putiacnc_core::i18n::tr("⚠ {pre}depth exceeds stock thickness.");
            let same_as_check = n.contains(deep.split_once("{pre}").map_or(deep, |(_, tail)| tail))
                && self.checks.iter().zip(&self.check_parts).any(|(f, &p)| p == 0 && matches!(f.kind, putiacnc_core::checks::Kind::Spoilboard | putiacnc_core::checks::Kind::TooDeep) && f.op == op);
            if same_as_check { continue; }
            let msg = match n.split_once(": ") { Some((a, rest)) if op.is_some() && a.starts_with("Op ") => putiacnc_core::i18n::tr_f("Operation {n}: {rest}", &[("n", &a.trim_start_matches("Op ")), ("rest", &rest)]), _ => n.clone() };
            self.checks.push(putiacnc_core::checks::Finding { kind: putiacnc_core::checks::Kind::Setting, op, mv: None, at: [0.0; 3], count: 1, msg, clamps: vec![] });
            self.check_parts.push(0);
        }
    }

    /// Pick up finished warnings; true while they are still being worked out.
    pub fn poll_checks(&mut self) -> bool {
        let Some(job) = &self.checks_job else { return false };
        match job.poll() {
            crate::jobs::Poll::Ready((v, f)) => {
                if v == self.out_ver {
                    let mut hits: Vec<(usize, Vec<usize>)> = vec![];
                    for x in f.iter().filter(|(_, x)| x.kind.about_clamps()).map(|(_, x)| x) {
                        for &c in &x.clamps { match hits.iter_mut().find(|h| h.0 == c) { Some(h) => h.1.extend(x.op), None => hits.push((c, x.op.into_iter().collect())) } }
                    }
                    self.clamp_hits = hits;
                    self.check_parts = f.iter().map(|(p, _)| *p).collect();
                    self.checks = f.into_iter().map(|(_, x)| x).collect();
                    self.checks_ver = v;
                    self.add_setting_warnings();
                }
                self.checks_job = None;
                // testing aid: press "Show in 3D" on this warning
                if let Some(i) = std::env::var("PUTIACNC_CHECK_SHOW").ok().and_then(|s| s.parse::<usize>().ok()) { if i < self.checks.len() { crate::checkui::show_in_3d(self, i); } }
                false
            }
            crate::jobs::Poll::Running => true,
            crate::jobs::Poll::Lost => { self.checks_job = None; false }
        }
    }

}
