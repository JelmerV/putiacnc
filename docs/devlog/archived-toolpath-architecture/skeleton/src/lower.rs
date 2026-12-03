//! Lowering: `Toolpath`s → `putiacnc_core::program::Program`. The one place that turns symbolic heights and feeds into numbers,
//! sequences tool changes and writes only the axes that change. In the real crate this is today's `Em` (`toolpath.rs`), fed from
//! `Toolpath` instead of being called by the strategies; this version is reduced to what the skeleton's tests need (no time
//! estimate, no length offsets, no manual spindle, no pass-comment suppression).
use crate::context::{MachiningContext, ToolSpec};
use crate::toolpath::{FeedClass, Step, Toolpath, Z};
use putiacnc_core::model::Units;
use putiacnc_core::program::{ArcTo, CommentKind, DwellWhy, Event, Meta, NumberFrom, Program, ToolRef, Xyz};

/// Job-wide frame: output units, work offset word, and the work zero in stock coordinates (`toolpath::zero_offsets` today).
pub struct JobFrame { pub units: Units, pub wcs: &'static str, pub zero: [f64; 2], pub safe: f64 }

/// One operation, planned.
pub struct PlannedOp<'a> {
    pub kind: &'a str,
    pub ctx: &'a MachiningContext,
    /// Air cut: every height goes up by this much (0 = a real cut).
    pub air_lift: f64,
    pub toolpath: Toolpath,
}

struct Lowerer<'a> {
    ev: Vec<Event>,
    cur: [f64; 3],
    feed: Option<f64>,
    tool: Option<&'a ToolSpec>,
    used: Vec<String>,
    zero: [f64; 2],
}

impl<'a> Lowerer<'a> {
    fn put(&mut self, cut: Option<f64>, x: f64, y: f64, z: f64) {
        let mut to = Xyz::NONE;
        if x != self.cur[0] { to.put(0, x - self.zero[0]); }
        if y != self.cur[1] { to.put(1, y - self.zero[1]); }
        if z != self.cur[2] { to.put(2, z); }
        let write_feed = cut.is_some() && cut != self.feed;
        if to.is_empty() && !write_feed { return; }
        self.ev.push(match cut {
            Some(f) => { self.feed = Some(f); Event::Feed { to, feed: f, write_feed } }
            None => Event::Rapid { to },
        });
        self.cur = [x, y, z];
    }

    fn feed_of(&self, f: FeedClass) -> f64 {
        let t = self.tool.expect("a tool is selected before the first move");
        match f { FeedClass::Cut => t.feed, FeedClass::Plunge => t.plunge, FeedClass::Scaled(k) => t.feed * k.clamp(0.01, 1.0) }
    }

    fn select(&mut self, t: &'a ToolSpec, safe: f64) {
        if self.tool.is_some_and(|c| c.id == t.id) { return; }
        if self.tool.is_some() {
            let [x, y, _] = self.cur;
            self.put(None, x, y, safe);
            self.ev.push(Event::SpindleOff);
            self.ev.push(Event::Stop { message: format!("Change to tool {}", t.id), optional: false });
        }
        if !self.used.contains(&t.id) { self.used.push(t.id.clone()); }
        let number = self.used.iter().position(|id| *id == t.id).map_or(1, |i| i as u16 + 1);
        self.ev.push(Event::ToolChange { tool: Box::new(ToolRef { id: t.id.clone(), name: t.id.clone(), number, length_offset: Some(number), from: NumberFrom::FirstUse, dia: t.dia, shape: format!("{:?}", t.shape).to_lowercase() }) });
        self.ev.push(Event::SpindleOn { rpm: t.rpm });
        self.feed = None;
        self.tool = Some(t);
    }
}

pub fn lower(frame: &JobFrame, ops: &[PlannedOp]) -> Result<Program, String> {
    let mut l = Lowerer { ev: vec![], cur: [frame.zero[0], frame.zero[1], frame.safe], feed: None, tool: None, used: vec![], zero: frame.zero };
    l.ev.push(Event::Comment { text: "PutiaCNC strategy skeleton".into(), kind: CommentKind::Info });
    l.ev.push(Event::Setup);
    let start_at = l.ev.len();
    l.ev.push(Event::Rapid { to: Xyz::new(None, None, Some(frame.safe)) });
    for op in ops {
        let (lift, safe) = (op.air_lift, op.ctx.heights.safe + op.air_lift);
        l.ev.push(Event::OperationStart { index: op.ctx.op_index, name: op.kind.into() });
        for pass in &op.toolpath.passes {
            let t = op.ctx.tools.get(pass.tool).ok_or_else(|| format!("operation {}: no {:?} tool", op.ctx.op_index + 1, pass.tool))?;
            l.select(t, safe);
            if pass.number > 0 {
                l.ev.push(Event::Comment { text: format!("Pass {}{}", pass.number, if pass.lap { ", levelling lap" } else { "" }), kind: CommentKind::Pass });
            }
            for s in &pass.steps {
                let [x, y, z] = l.cur;
                match *s {
                    Step::Rapid { xy, z: zz } => {
                        let z = match zz { Some(Z::Clear) => safe, Some(Z::At(h)) => h + lift, None => z };
                        let [x, y] = xy.unwrap_or([x, y]);
                        l.put(None, x, y, z);
                    }
                    Step::Plunge { z: zz } => { let f = l.feed_of(FeedClass::Plunge); l.put(Some(f), x, y, zz + lift); }
                    Step::Feed { to, feed } => { let f = l.feed_of(feed); l.put(Some(f), to[0], to[1], to[2] + lift); }
                    Step::Arc { to, center, cw, feed } => {
                        let f = l.feed_of(feed);
                        let write_feed = Some(f) != l.feed;
                        l.feed = Some(f);
                        let c = [center[0] - frame.zero[0], center[1] - frame.zero[1]];
                        let to3 = Xyz::new(Some(to[0] - frame.zero[0]), Some(to[1] - frame.zero[1]), Some(to[2] + lift));
                        l.ev.push(Event::Arc(Box::new(ArcTo { to: to3, center: c, cw, feed: f, write_feed })));
                        l.cur = [to[0], to[1], to[2] + lift];
                    }
                    Step::Dwell { seconds } => l.ev.push(Event::Dwell { seconds, why: DwellWhy::Requested }),
                }
            }
        }
        let [x, y, _] = l.cur;
        l.put(None, x, y, safe);
        l.ev.push(Event::OperationEnd { index: op.ctx.op_index });
    }
    if l.tool.is_some() { l.ev.push(Event::SpindleOff); }
    l.ev.push(Event::ProgramEnd { park: Some(Xyz::new(Some(0.0), Some(0.0), None)) });
    Ok(Program { meta: Meta { units: frame.units, wcs: frame.wcs, start_at, troch: vec![] }, events: l.ev })
}
