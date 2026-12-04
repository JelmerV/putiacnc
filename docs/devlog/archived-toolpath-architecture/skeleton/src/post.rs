//! A basic post-processor trait over the existing IR (`putiacnc_core::program::Program`).
//!
//! The real crate already has the right boundary (`putiacnc_core::post::Post`: `caps`, `properties`, `render`, `read_back`), with
//! a template engine behind it. This trait is the minimal shape of that boundary for a hand-written post: implement `event`, and
//! `render` keeps the source map (output line → event) that the G-code tab and the 3D preview use.
use putiacnc_core::model::Units;
use putiacnc_core::post::{Caps, PostError, Rendered};
use putiacnc_core::program::{CommentKind, Event, Meta, Program};

/// What a post remembers between events (modal state). Kept outside the post so `render` can take `&self` and run on many threads.
#[derive(Debug, Default)]
pub struct PostState {
    /// Last position written, in output units.
    pub pos: [f64; 3],
    pub feed: Option<f64>,
    pub units: Option<Units>,
}

pub trait PostProcessor: Send + Sync {
    fn name(&self) -> &str;

    /// What the controller can do. The generator reads this before it plans (who changes tools, arcs, dwell unit); it never asks
    /// which controller it is.
    fn caps(&self) -> &Caps;

    fn header(&self, _meta: &Meta, _out: &mut Vec<String>) {}

    /// The lines one event writes (none is fine).
    fn event(&self, st: &mut PostState, ev: &Event, out: &mut Vec<String>) -> Result<(), PostError>;

    fn footer(&self, _out: &mut Vec<String>) {}

    fn render(&self, prog: &Program) -> Result<Rendered, PostError> {
        let mut st = PostState { units: Some(prog.meta.units), ..PostState::default() };
        let (mut lines, mut source) = (Vec::new(), Vec::new());
        let mut buf = Vec::new();
        self.header(&prog.meta, &mut buf);
        source.extend(std::iter::repeat_n(None, buf.len()));
        lines.append(&mut buf);
        for (i, ev) in prog.events.iter().enumerate() {
            self.event(&mut st, ev, &mut buf)?;
            source.extend(std::iter::repeat_n(Some(i), buf.len()));
            lines.append(&mut buf);
        }
        self.footer(&mut buf);
        source.extend(std::iter::repeat_n(None, buf.len()));
        lines.append(&mut buf);
        Ok(Rendered { lines, source, extension: "nc".into(), ..Rendered::default() })
    }
}

fn n(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A plain GRBL-style post in about forty lines: G0/G1/G2/G3, M3/M5, G4 P, M0, M30.
#[derive(Default)]
pub struct MinimalGrbl { caps: Caps }

impl PostProcessor for MinimalGrbl {
    fn name(&self) -> &str { "Minimal GRBL" }
    fn caps(&self) -> &Caps { &self.caps }

    fn event(&self, st: &mut PostState, ev: &Event, out: &mut Vec<String>) -> Result<(), PostError> {
        let k = if st.units == Some(Units::Imperial) { 1.0 / 25.4 } else { 1.0 };
        let axes = |to: &putiacnc_core::program::Xyz, st: &mut PostState| -> String {
            let mut s = String::new();
            for (i, a) in ["X", "Y", "Z"].iter().enumerate() {
                if let Some(v) = to.get(i) { st.pos[i] = v * k; s.push_str(&format!(" {a}{}", n(v * k))); }
            }
            s
        };
        match ev {
            Event::Comment { text, kind } if *kind != CommentKind::Pass => out.push(format!("({})", text.replace(['(', ')'], ""))),
            Event::Comment { .. } | Event::OperationStart { .. } | Event::OperationEnd { .. } => {}
            Event::Setup => out.push(format!("{} G90 G17 G94 G54", if st.units == Some(Units::Imperial) { "G20" } else { "G21" })),
            Event::ToolChange { tool } => out.push(format!("(Tool {}: {} {} mm)", tool.number, tool.name, n(tool.dia))),
            Event::SpindleOn { rpm } => out.push(format!("M3 S{}", rpm.round())),
            Event::SpindleOff => out.push("M5".into()),
            Event::Dwell { seconds, .. } => out.push(format!("G4 P{}", n(*seconds))),
            Event::Rapid { to } => { let a = axes(to, st); out.push(format!("G0{a}")); }
            Event::Feed { to, feed, write_feed } => {
                let a = axes(to, st);
                let f = if *write_feed { format!(" F{}", n(feed * k)) } else { String::new() };
                out.push(format!("G1{a}{f}"));
            }
            Event::Arc(c) => {
                let (sx, sy) = (st.pos[0], st.pos[1]);
                let a = axes(&c.to, st);
                let f = if c.write_feed { format!(" F{}", n(c.feed * k)) } else { String::new() };
                out.push(format!("{}{a} I{} J{}{f}", if c.cw { "G2" } else { "G3" }, n(c.center[0] * k - sx), n(c.center[1] * k - sy)));
            }
            Event::Stop { message, optional } => { out.push(format!("({})", message.replace(['(', ')'], ""))); out.push(if *optional { "M1" } else { "M0" }.into()); }
            Event::ProgramEnd { park } => {
                if let Some(p) = park { let a = axes(p, st); if !a.is_empty() { out.push(format!("G0{a}")); } }
                out.push("M30".into());
            }
        }
        Ok(())
    }
}
