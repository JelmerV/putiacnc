//! Toolpath and G-code generation. This is a direct port of the browser app's `build()`
//! so the two produce the same output for the same project.
use crate::i18n::{tr, tr_f, tr_n};
use crate::clip::{self, Path};
use crate::model::*;
use crate::program::{CommentKind, Event, Meta, Program, ToolRef, Xyz};
use crate::post::{DwellUnit, Post, PostCtx, PropValue, SpindleCtl, ToolChangeMode, ToolNumbers};
pub use crate::post::{number_lines, stop_message};

mod cut;
mod emit;
mod geom;
pub mod oppath;
mod strategy;

pub use cut::finish_depths;
pub use strategy::relief::relief_depth;
pub(crate) use emit::{zero_offsets, zero_text};
pub(crate) use geom::inside_eo;
use cut::{apply_starts, assign_manual_tabs, no_toolpath_reason, start_points, Job, OpCtx};
use emit::{op_pause, select_tool, Em, ToolSt};
use geom::S;
use oppath::{Cancel, GenError};
use strategy::{draw::Draw, photo::Photo, relief::Relief, OpInput, OpTools, Strategy};

/// A tool's name as the G-code writes it in a comment: plain ASCII, no brackets (the posts' `comment` filter).
pub(crate) fn tool_label(name: &str) -> String { crate::post::text::comment_text(name) }

#[derive(Debug, Clone)]
pub struct Move {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub cut: bool,
    /// Minutes, including the machine's time correction.
    pub dt: f64,
    /// The speed it is programmed at, mm/min (the machine's rapid rate for a rapid).
    pub feed: f64,
    /// The machine stands still before this move (the spindle starting, a dwell, a tool change): it starts from rest.
    pub stop: bool,
    /// 1-based pass number inside the operation (0 = approach).
    pub pass: usize,
    pub op: usize,
    /// Made with the operation's second tool (inlay operations use a V-bit and a flat end mill).
    pub alt: bool,
    /// Cut with the operation's third tool (the detail ball of a relief).
    pub det: bool,
    /// The flat lap that levels the floor after the ramped passes: part of the last pass, not a pass of its own.
    pub lap: bool,
}

impl Move {
    /// Which of the operation's tools cuts this move: 0 its tool, 1 its second tool, 2 its detail tool.
    pub fn which(&self) -> usize { if self.det { 2 } else { self.alt as usize } }
    /// The move's tool slot in the simulation (three per operation).
    pub fn slot(&self) -> usize { self.op * 3 + self.which() }
}

/// Where the generated toolpath leaves a holding tab uncut: the middle of the tab on the toolpath
/// and the direction of the path there. Lets the drawing show the tabs where they really are.
#[derive(Debug, Clone)]
pub struct TabMark {
    /// Index of the operation.
    pub op: usize,
    pub mid: [f64; 2],
    pub dir: [f64; 2],
}

/// The note for an operation without shapes, and whether a note is one (in the language in use: `pieces` and `split` drop them).
pub fn no_shapes_note(k: usize) -> String { tr_f("Op {n} has no shapes.", &[("n", &(k + 1))]) }
pub fn is_no_shapes_note(note: &str) -> bool {
    let t = tr("Op {n} has no shapes.");
    let (a, b) = t.split_once("{n}").unwrap_or((t, ""));
    note.len() > a.len() + b.len() && note.starts_with(a) && note.ends_with(b) && note[a.len()..note.len() - b.len()].chars().all(|c| c.is_ascii_digit())
}

#[derive(Debug, Clone)]
pub struct Output {
    /// The G-code text: the program as the job's post writes it. `summary::add_header`, `split` and `pieces` edit these lines
    /// afterwards (a header, file comments), so for their outputs the lines hold more than `program` renders.
    pub lines: Vec<String>,
    /// The source map, one entry per line of `lines`: the index of the event in `program` that wrote the line (`Rendered.source`), `None`
    /// for the machine's own start and end code and for the lines added after rendering (the summary header, the comments of `split`).
    /// Lines are only ever added through [`Output::insert_lines`], which keeps the two in step. The G-code tab and the 3D preview link a
    /// line to its step through it (`gcodelink`), whatever the post writes.
    pub source: Vec<Option<usize>>,
    /// What the generator decided, as events (`program.rs`), before it was written as text.
    pub program: Program,
    pub moves: Vec<Move>,
    pub time_min: f64,
    pub cut_time_min: f64,
    pub cut_len_mm: f64,
    pub notes: Vec<String>,
    pub tab_marks: Vec<TabMark>,
    /// The lines are numbered (`N10 …`; the post's `line_numbers` property): `summary::add_header` numbers its header too.
    pub numbered: bool,
    /// The post's file extension (without the dot) and line ending: how the program is written to a file (`write_program`).
    pub extension: String,
    pub line_ending: crate::post::LineEnding,
    /// Comment syntax for summary and split-file annotations added after rendering.
    pub comments: crate::post::CommentStyle,
}

impl Output {
    /// The text as one string, lines joined by `\n` (for the G-code tab, the clipboard and the golden files). A file is written with
    /// the post's line ending: `program_text`.
    pub fn gcode(&self) -> String { self.lines.join("\n") }

    /// The program as its file holds it: the post's line ending after every line for a CRLF post (as VCarve writes them), lines
    /// joined by `\n` for an LF post (with no newline after the last, as PutiaCNC always wrote them). Every line counts, the summary
    /// header and the comments `split` and `pieces` add included; a line never holds a line break of its own.
    pub fn program_text(&self) -> String {
        match self.line_ending {
            crate::post::LineEnding::Lf => self.gcode(),
            crate::post::LineEnding::Crlf => {
                let mut s = String::with_capacity(self.lines.iter().map(|l| l.len() + 2).sum());
                for l in &self.lines { s.push_str(l); s.push_str("\r\n"); }
                s
            }
        }
    }

    /// Puts `new` in before line `at` (at most the end), with no event in the source map: the summary header, the comments of a split
    /// file. The one way lines are added after rendering, so `source` always has one entry per line.
    pub fn insert_lines(&mut self, at: usize, new: Vec<String>) {
        let at = at.min(self.lines.len());
        // an output made by hand (tests) may have no map: it gets one of the right length first
        if self.source.len() != self.lines.len() { self.source.resize(self.lines.len(), None); }
        let n = new.len();
        self.lines.splice(at..at, new);
        self.source.splice(at..at, std::iter::repeat_n(None, n));
    }

    /// `path` with the post's extension when it has none ("job" → "job.nc", "job.tap" stays).
    pub fn file_path(&self, path: &std::path::Path) -> std::path::PathBuf {
        if path.extension().is_some() || self.extension.is_empty() { path.to_path_buf() } else { path.with_extension(&self.extension) }
    }

    /// Writes the program to `path` (with the post's extension when the path has none): `program_text`. Returns the path written.
    pub fn write_program(&self, path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
        let p = self.file_path(path);
        std::fs::write(&p, self.program_text())?;
        Ok(p)
    }

    /// Where the estimated time goes, per operation (the index in the project's list): cutting moves, and moves between cuts.
    /// The time the moves do not account for is the wait for the spindle. Pauses for the operator and tool changes by hand
    /// take no time here, as in `time_min`. `n_ops` makes the list at least that long.
    pub fn timing(&self, n_ops: usize) -> Timing {
        let n = self.moves.iter().map(|m| m.op + 1).max().unwrap_or(0).max(n_ops);
        let mut ops = vec![OpTime::default(); n];
        for m in &self.moves {
            if m.cut { ops[m.op].cut += m.dt; } else { ops[m.op].travel += m.dt; }
        }
        let moved: f64 = ops.iter().map(|o| o.cut + o.travel).sum();
        Timing { ops, waits: (self.time_min - moved).max(0.0) }
    }
}

/// Minutes one operation takes: cutting, and moving between cuts (rapids, plunges, retracts).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct OpTime { pub cut: f64, pub travel: f64 }
impl OpTime { pub fn total(&self) -> f64 { self.cut + self.travel } }

/// The estimated time, split up. `ops` plus `waits` add up to the output's `time_min`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Timing {
    pub ops: Vec<OpTime>,
    /// Minutes waiting for the spindle to come up to speed.
    pub waits: f64,
}

// ---------- number formatting identical to JavaScript's +n.toFixed(d) and String(n) ----------
pub fn to_fixed(v: f64, dec: usize) -> f64 {
    if !v.is_finite() { return v; }
    // Rust's own rounding is exact, and differs from JavaScript's only on an exact tie (half up there, half to even here). A tie needs
    // v * 2^(dec+1) to be a whole number, a test that is exact in floating point; everything else takes the short way, which is much
    // faster than writing 40 decimals (it matters for the hundreds of thousands of numbers of a 3D relief).
    if dec <= 15 && v.abs() < 1e15 && (v * 2f64.powi(dec as i32 + 1)).fract() != 0.0 {
        let s = format!("{:.*}", dec, v.abs());
        if let Ok(n) = s.replace('.', "").parse::<u128>() {
            let r = n as f64 / 10f64.powi(dec as i32);
            return if v < 0.0 { -r } else { r };
        }
    }
    to_fixed_exact(v, dec)
}

/// `to_fixed` the long way: the exact decimal expansion, rounded half up.
fn to_fixed_exact(v: f64, dec: usize) -> f64 {
    // a number this large has no fraction to round (and would overflow the integer below)
    if v.abs() >= 1e22 { return v; }
    let neg = v < 0.0;
    let s = format!("{:.40}", v.abs());
    let (ip, fp) = s.split_once('.').unwrap();
    let mut digits = String::from(ip);
    digits.push_str(&fp[..dec]);
    let next = fp.as_bytes()[dec];
    let mut n: u128 = digits.parse().unwrap();
    if next >= b'5' { n += 1; }
    let r = n as f64 / 10f64.powi(dec as i32);
    if neg { -r } else { r }
}
pub fn num(v: f64) -> String { if v == 0.0 { "0".into() } else { format!("{}", v) } }

// ---------- tool geometry ----------
#[derive(Debug, Clone, Copy)]
pub struct ToolGeo {
    pub r: f64, pub shape: ShapeKind, pub cone: bool, pub tn: f64,
    /// Depth at which the cutting edge reaches the full diameter (V-bits, tapers, ball noses).
    pub z_full: f64,
    /// Tip radius of a cone-shaped tool (0 = sharp).
    pub rt: f64,
    /// Arc profile bit: radius of the arc that forms the cutting edge, and whether it is concave.
    pub arc: f64,
    pub concave: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeKind { Flat, Ball, Bull, VBit, Engrave, Taper, Arc }

impl ShapeKind {
    pub fn parse(s: &str) -> Self {
        match s { "ball" => Self::Ball, "bull" => Self::Bull, "vbit" => Self::VBit, "engrave" => Self::Engrave, "taper" => Self::Taper, "arc" => Self::Arc, _ => Self::Flat }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Flat => "Flat end mill", Self::Ball => "Ball nose", Self::Bull => "Bull nose", Self::VBit => "V-bit", Self::Engrave => "Engraving bit", Self::Taper => "Tapered ball nose", Self::Arc => "Arc profile bit" }
    }
}

impl ToolGeo {
    pub fn new(t: &Tool) -> Self {
        let r = t.dia / 2.0;
        let shape = ShapeKind::parse(&t.shape);
        let cone = matches!(shape, ShapeKind::VBit | ShapeKind::Engrave | ShapeKind::Taper);
        let ang = if t.angle != 0.0 { t.angle } else { 60.0 };
        let half = ang.clamp(10.0, 150.0) * std::f64::consts::PI / 360.0;
        let tn = half.tan();
        // the tip sphere has to fit inside the diameter
        let rt = if cone && t.tip.is_finite() { t.tip.clamp(0.0, r / half.cos()) } else { 0.0 };
        // the arc cannot be tighter than the bit is wide
        // a concave arc cannot be tighter than the bit is wide; a convex one smaller than the bit radius leaves a flat bottom
        let arc = if shape == ShapeKind::Arc {
            let a = if t.arc.is_finite() { t.arc } else { r };
            if t.concave { a.max(r) } else { a.max(0.05) }
        } else { 0.0 };
        let mut g = ToolGeo { r, shape, cone, tn, z_full: 0.0, rt, arc, concave: shape == ShapeKind::Arc && t.concave };
        g.z_full = if cone || matches!(shape, ShapeKind::Ball | ShapeKind::Arc) { g.rise(r) } else { 0.0 };
        g
    }
    /// Height of the cutting edge above the tip at distance `rho` from the axis (infinity beyond the tool).
    /// A cone with a tip radius is a cone ending in a sphere that touches it.
    pub fn rise(&self, rho: f64) -> f64 {
        if rho > self.r + 1e-12 { return f64::INFINITY; }
        let rho = rho.max(0.0);
        if self.cone {
            if self.rt <= 0.0 { return rho / self.tn; }
            let (sin_a, cos_a) = { let a = self.tn.atan(); (a.sin(), a.cos()) };
            let (rho_t, z_t) = (self.rt * cos_a, self.rt * (1.0 - sin_a));
            if rho <= rho_t { return self.rt - (self.rt * self.rt - rho * rho).max(0.0).sqrt(); }
            return z_t + (rho - rho_t) / self.tn;
        }
        if self.shape == ShapeKind::Ball { return self.r - (self.r * self.r - rho * rho).max(0.0).sqrt(); }
        if self.shape == ShapeKind::Arc {
            let rs = self.arc;
            let sag = |u: f64| rs - (rs * rs - u * u).max(0.0).sqrt();
            // convex: part of a sphere; concave: the same arc turned over, flaring out towards the rim
            if self.concave { return sag(self.r) - sag(self.r - rho); }
            // flat bottom of radius r - rs when the arc is tighter than the bit
            let flat = (self.r - rs).max(0.0);
            return sag((rho - flat).max(0.0));
        }
        0.0
    }
    /// Radius of the cutting edge at the surface when the tip is `d` below it.
    pub fn r_at(&self, d: f64) -> f64 {
        let d = d.max(0.0);
        if self.cone {
            if self.rt <= 0.0 { return self.r.min(d * self.tn); }
            let (sin_a, cos_a) = { let a = self.tn.atan(); (a.sin(), a.cos()) };
            let (rho_t, z_t) = (self.rt * cos_a, self.rt * (1.0 - sin_a));
            let r = if d <= z_t { (2.0 * self.rt * d - d * d).max(0.0).sqrt() } else { rho_t + (d - z_t) * self.tn };
            return r.min(self.r);
        }
        if self.shape == ShapeKind::Ball { return if d >= self.r { self.r } else { (2.0 * self.r * d - d * d).max(0.0).sqrt() }; }
        if self.shape == ShapeKind::Arc {
            // the profile only rises, so find where it reaches height d
            if d >= self.rise(self.r) { return self.r; }
            let (mut lo, mut hi) = (0.0, self.r);
            for _ in 0..50 { let mid = (lo + hi) / 2.0; if self.rise(mid) < d { lo = mid; } else { hi = mid; } }
            return (lo + hi) / 2.0;
        }
        self.r
    }
}


/// How far above the stock an air cut runs: 10 mm, or more when the operation is deeper than that, so that even its lowest move stays 2 mm above the stock.
fn air_lift(depth: f64) -> f64 { 10.0_f64.max(depth + 2.0) }

/// `tool` with an operation's custom feeds and speeds, held to the machine's limits (with a note when they were held).
fn custom_tool(cf: &CustomFeeds, tool: &Tool, machine: &Machine, notes: &mut Vec<String>, pre: &str, which: &str) -> Tool {
    let asked = cf.apply(tool);
    let what = machine.hold_text(&asked);
    if !what.is_empty() {
        let who = if which.is_empty() { String::new() } else { format!(" ({which})") };
        notes.push(tr_f("⚠ {pre}Custom feeds and speeds{who} held to the machine's limits: {what}.", &[("pre", &pre), ("who", &who), ("what", &what)])); // the sign first, like every warning note
    }
    machine.hold(&asked)
}

/// Numbers no machine could use: a damaged or hand-edited project file can hold them, and they would make the generator run for
/// hours, use all the memory or write infinite times. They are refused with a message instead.
fn sanity(data: &ProjectData) -> Result<(), String> {
    let ok = |v: f64, max: f64| v.is_finite() && v.abs() <= max;
    let st = &data.stock;
    if !(ok(st.w, 1e5) && ok(st.h, 1e5) && ok(st.t, 1e5)) { return Err(tr("The stock size is out of range (up to 100 m).").into()); }
    if !ok(data.job.safe, 1e4) { return Err(tr("The safe Z is out of range.").into()); }
    for t in &data.tools {
        if !(ok(t.dia, 1e3) && ok(t.pd, 1e4) && ok(t.so, 1e4) && ok(t.feed, 1e6) && ok(t.plunge, 1e6) && ok(t.rpm, 1e6)) {
            return Err(tr_f("Tool {v}: a value is out of range.", &[("v", &(if t.name.is_empty() { &t.id } else { &t.name }))]));
        }
    }
    if data.loops.iter().any(|l| l.pts.iter().any(|v| !ok(*v as f64, 1e9))) { return Err(tr("A shape has a point far outside any work area.").into()); }
    for o in &data.ops {
        if !ok(o.p.depth, 1e4) { return Err(tr("An operation's depth is out of range.").into()); }
    }
    Ok(())
}

/// The program for a project, written with its machine's post (`post::for_machine`: the built-in the machine copy names, or the
/// machine's own package that the copy carries) and the machine's property values (`Machine.post_props`). A machine whose own post
/// is missing or does not load is the error.
pub fn generate(data: &ProjectData, units: Units) -> Result<Output, String> {
    let mut m = data.machine.clone().unwrap_or_default();
    crate::machines::normalize(&mut m);
    let post = crate::post::for_machine(&m)?;
    generate_with(data, units, &*post, &m.post_props)
}

/// `generate` with a given post and its property values (`PostCtx.props`), whatever the machine copy names: for tests and test posts.
pub fn generate_with(data: &ProjectData, units: Units, post: &dyn Post, props: &std::collections::BTreeMap<String, PropValue>) -> Result<Output, String> {
    sanity(data)?;
    let ku = units.factor();
    let un = units.name();
    let imp = units == Units::Imperial;
    let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
    let st = &data.stock;
    let mut machine = data.machine.clone().unwrap_or_default();
    // a speed or time factor of zero would make the time infinite
    crate::machines::normalize(&mut machine);
    if imp && !post.writes_inches() { return Err(crate::post::inch_refused(post, &machine)); }
    let mut limit_notes: Vec<String> = Vec::new();
    let limited;
    let data = if machine.rpm_min.is_some() || machine.rpm_max.is_some() || machine.feed_max.is_some() || machine.plunge_max.is_some() {
        let mut d = data.clone();
        let used = serde_json::to_string(&d.ops).unwrap_or_default();
        for t in d.tools.iter_mut() {
            if !used.contains(&format!("\"{}\"", t.id)) { continue; }
            let (r0, f0, p0) = (t.rpm, t.feed, t.plunge);
            let h = machine.hold(t);
            let mut what: Vec<String> = vec![];
            if h.rpm != r0 { what.push(format!("spindle {} rpm (tool: {})", num(h.rpm), num(r0))); }
            if h.feed != f0 { what.push(format!("feed {} {}/min (tool: {})", num(fl(h.feed)), un, num(fl(f0)))); }
            if h.plunge != p0 { what.push(format!("plunge {} {}/min (tool: {})", num(fl(h.plunge)), un, num(fl(p0)))); }
            if !what.is_empty() { limit_notes.push(tr_f("⚠ {tool}: held to the machine's limits, {what}.", &[("tool", &if t.name.is_empty() { tr("Tool") } else { &t.name }), ("what", &what.join(", "))])); }
        }
        for t in d.tools.iter_mut() { *t = machine.hold(t); }
        limited = d;
        &limited
    } else { data };
    // air cut is per operation; an old project-level flag still applies to every operation
    let sz_init = data.job.safe + if data.job.air { 10.0 } else { 0.0 };
    let (ox, oy) = zero_offsets(st);
    let zt = if st.zm == "top" { 0.0 } else { st.t - st.zh };
    // what the controller can do decides what is emitted; the post writes the text at the end
    let caps = post.caps();
    let manual_spindle = caps.spindle == SpindleCtl::Manual;
    let mut e = Em { ev: vec![], cur: [ox, oy, sz_init], lf: None, time: 0.0, tc: 0.0, pn: 0, oi: 0, lap: false, pw: None, last_ring: None, link_ok: false, troch: vec![], moves: vec![], last_ev: 0, alt: false, det: false, marks: vec![], lead_skipped: 0, helix_skipped: 0, ox, oy, zt, ku, imp, rap: machine.rapid, tsc: machine.tsc, spin: if manual_spindle || caps.dwell == DwellUnit::None { 0.0 } else { machine.spin_up_s() }, rates: machine.rates(), capped: 0, manual_spindle, atc: caps.tool_change_halts(),
                    length_offset: caps.length_offset, rearm: false, stop_prop: crate::post::bool_prop_of(post, props, crate::post::STOP_SPINDLE_BEFORE_TOOL_CHANGE),
                    change_z: crate::post::number_prop(post, props, crate::post::PARK_Z).filter(|_| caps.tool_change_halts()).map(|pz| pz - zt), used: vec![], known: [false; 2] };
    let mut notes: Vec<String> = limit_notes;

    if data.loops.iter().filter(|l| l.ops.is_empty() || !l.ops.iter().all(|id|data.ops.iter().any(|o|o.id==*id && o.p.surf))).any(|l| l.pts.chunks_exact(2).any(|p| (p[0] as f64) < 0.0 || (p[1] as f64) < 0.0 || (p[0] as f64) > st.w * S || (p[1] as f64) > st.h * S)) {
        notes.push(tr("⚠ Shapes extend beyond the stock.").into());
    }
    if data.loops.iter().any(|l| !data.ops.iter().any(|o| l.uses_operation(o.id))) { notes.push(tr("Some shapes have no operation (not machined).").into()); }
    if st.w > machine.x + 1e-6 || st.h > machine.y + 1e-6 || st.t > machine.z + 1e-6 {
        notes.push(tr_f("⚠ The stock is larger than the machine work area ({v} × {v2} × {v3} {un}).", &[("v", &num(fl(machine.x))), ("v2", &num(fl(machine.y))), ("v3", &num(fl(machine.z))), ("un", &un)]));
    }
    e.comment(CommentKind::Info, format!("PutiaCNC - {}", post.name()));
    e.comment(CommentKind::Info, format!("Stock {} x {} x {} {}; {}", num(fl(st.w)), num(fl(st.h)), num(fl(st.t)), un, zero_text(st, units)));
    // units, absolute, plane, feed mode and the work coordinate system (G54 unless the job says another), as the post writes them
    e.ev.push(Event::Setup);

    // the machine's own start lines (the post's `start_code` property) go in front of this event, after arc fitting, so the fitting
    // never sees them
    let start_at = e.ev.len();

    // the tool may be wherever the last job or the zeroing left it, so lift to safe Z before anything moves sideways
    // (the moves below assume the tool is already there and write nothing, so this one has no move of its own). Not with length offsets:
    // a work Z means nothing before the first tool's G43, so the post's own header lifts (G53 G0 Z0), and after the first tool change the
    // first move goes across, then down to this height (`Em::go`)
    if !caps.length_offset { e.ev.push(Event::Rapid { to: Xyz::new(None, None, Some(sz_init + zt)) }); }
    let mut ts = ToolSt::default();
    let mut any = false;

    let cancel = Cancel::never();
    for (k, o) in data.ops.iter().enumerate() {
        e.end_op();
        e.ev.push(Event::OperationStart { index: k, name: o.p.kind.clone() });
        e.oi = k;
        let pre = format!("Op {}: ", k + 1);
        let standalone: Option<&dyn Strategy> = match o.p.kind.as_str() {
            "relief" => Some(&Relief),
            "photo" => Some(&Photo),
            "draw" => Some(&Draw),
            _ => None,
        };
        if let Some(strat) = standalone {
            let input = OpInput {
                k,
                op: o,
                shapes: data.loops.iter().filter(|l| l.uses_operation(o.id)).collect(),
                tools: OpTools {
                    main: data.tools.iter().find(|t| t.id == o.p.tool),
                    second: o.p.second_tool().and_then(|id| data.tools.iter().find(|t| t.id == id)),
                    detail: o.p.detail_tool().and_then(|id| data.tools.iter().find(|t| t.id == id)),
                },
                data,
                machine: &machine,
                units,
            };
            let prep = strat.prepare(&input, &cancel).map_err(|err| match err {
                GenError::Failed(s) => s,
                GenError::Cancelled => "Cancelled".into(),
            })?;
            let planned = strat.plan(&prep, &input, e.cur).map_err(|err| match err {
                GenError::Failed(s) => s,
                GenError::Cancelled => "Cancelled".into(),
            })?;
            notes.extend(prep.notes);
            notes.extend(planned.notes);
            e.marks.extend(planned.marks);
            e.emit_op(&mut ts, &planned.path, &planned.tools);
            debug_assert_eq!(planned.path.end, e.cur, "OpPath.end diverged from Em.cur on op {} ({})", k + 1, o.p.kind);
            if planned.produced { any = true; }
            continue;
        }
        let mut mine: Vec<&LoopData> = data.loops.iter().filter(|l| l.uses_operation(o.id)).collect();
        if o.p.kind != "drill" {
            let n = mine.len();
            mine.retain(|l| !crate::shapes::is_point(l));
            if mine.len() < n { notes.push(tr_f("{pre}{n} drill point(s) skipped: only Drill operations use points.", &[("pre", &pre), ("n", &(n - mine.len()))])); }
        }
        if mine.is_empty() { notes.push(no_shapes_note(k)); continue; }
        let tool = data.tools.iter().find(|t| t.id == o.p.tool)
            .ok_or_else(|| tr_f("Operation {n}: choose a tool (Manage… to create one)", &[("n", &(k + 1))]))?;
        if tool.shape == "pen" { return Err(tr_f("Operation {n}: a pen only draws; use a Draw operation for it, or choose a cutting tool", &[("n", &(k + 1))])); }
        // this operation's own feeds and speeds, held to the machine's limits like the tool's
        let tool_own;
        let tool = match &o.p.custom {
            Some(cf) => { tool_own = custom_tool(cf, tool, &machine, &mut notes, &pre, if matches!(o.p.kind.as_str(), "inlay" | "plug") { "V-bit" } else { "" }); &tool_own }
            None => tool,
        };
        let (dia, so, pd, feed, plunge) = (tool.dia, tool.so, tool.pd, tool.feed, tool.plunge);
        let depth = o.p.depth;
        let z0 = if o.p.air || data.job.air { air_lift(depth) } else { 0.0 };
        let sz = data.job.safe + z0;
        if !(dia > 0.0 && depth > 0.0 && pd > 0.0 && so > 0.0 && feed > 0.0 && plunge > 0.0) {
            return Err(tr_f("Operation {n}: check tool, depth and feed values", &[("n", &(k + 1))]));
        }
        let kind = o.p.kind.as_str();
        let geo = ToolGeo::new(tool);
        let rr = dia / 2.0;
        // In-place duplicates remain separate editable objects, but an identical closed contour must be cut once.
        // Feeding it twice to the even-odd region would cancel it (and duplicate on-line profile cuts).
        let mut seen_closed = std::collections::HashSet::new();
        let closed: Vec<Path> = mine.iter().filter(|l| l.closed() && l.pts.len() / 2 > 2)
            .filter(|l| seen_closed.insert(l.pts.as_slice())).map(|l| l.path()).collect();
        let open: Vec<Path> = mine.iter().filter(|l| !l.closed()).map(|l| l.path()).collect();
        if depth > st.t { notes.push(tr_f("⚠ {pre}depth exceeds stock thickness.", &[("pre", &pre)])); }
        // drilling goes by each shape's centre; the union of the shapes (slow when there are many) is not needed
        let region = if kind == "drill" { Vec::new() } else { clip::simplify_even_odd(&closed) };
        if kind != "online" && kind != "drill" && !open.is_empty() { notes.push(tr_f("{pre}{n} open path(s) skipped.", &[("pre", &pre), ("n", &open.len())])); }

        let pd = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(pd);
        let nz = (depth / pd - 1e-9).ceil() as usize;
        // a pass depth of a thousandth of the depth would write millions of passes (and run the computer out of memory)
        if nz > 5000 { return Err(tr_f("Operation {n}: a pass depth of {v2} {un} for a depth of {v3} {un2} would take {nz} passes; raise the pass depth.", &[("n", &(k + 1)), ("v2", &num(pd / ku)), ("un", &un), ("v3", &num(fl(depth))), ("un2", &un), ("nz", &nz)])); }
        let zs: Vec<f64> = (0..nz).map(|i| -(depth / nz as f64) * (i as f64 + 1.0)).collect();
        // the finishing pass of the walls (when there is one) only takes a thin layer: it may go deeper per step than the passes before it
        let (fz, fz_limited) = finish_depths(&zs, tool.flute, o.p.f_pass);
        let tab_h = o.p.tab_h.unwrap_or(2.0);
        let tabs_req = o.p.tabs && (kind == "outside" || kind == "inside" || kind == "online"); // open paths on a line are cut without tabs
        let tabs_on = tabs_req && tab_h > 0.0 && tab_h < depth - 1e-6;
        let adapt = o.p.adaptive && kind == "pocket";
        let so = if adapt { o.p.adaptive_so.filter(|v| *v > 0.0).unwrap_or(12.0).clamp(2.0, 40.0) } else { so };
        let mut ctx = OpCtx { kind, dia, so, adapt, plunge, feed, ramp: o.p.ramp, rev: false, helix: if o.p.helix && matches!(kind, "outside" | "inside" | "pocket") { Some((o.p.helix_d.filter(|v| *v > 0.0).unwrap_or(100.0).clamp(20.0, 400.0), o.p.helix_a.filter(|v| *v > 0.0).unwrap_or(3.0).clamp(0.5, 45.0))) } else { None }, z0, sz, zs: zs.clone(),
            tabs_on, ztab: -(depth - tab_h), tab_w: o.p.tab_w.unwrap_or(5.0), tab_n: o.p.tab_n.unwrap_or(4.0),
            lead: if kind == "outside" || kind == "inside" { o.p.lead.filter(|r| *r > 0.0).unwrap_or(0.0) } else { 0.0 },
            slow: if matches!(kind, "outside" | "inside" | "pocket") { o.p.cslow.filter(|p| *p > 0.0 && *p < 100.0).map_or(0.0, |p| p / 100.0) } else { 0.0 },
            troch: if kind == "pocket" && !adapt && o.p.troch { Some((dia * 0.2, dia * o.p.troch_so.filter(|v| *v > 0.0).unwrap_or(20.0).clamp(3.0, 60.0) / 100.0)) } else { None } };

        if kind == "inlay" || kind == "plug" {
            if strategy::inlay::inlay_op(&mut e, &mut ts, &mut notes, data, &machine, o, k, &pre, tool, &geo, &region, depth, z0, sz, ku, un, imp)? {
                any = true;
            }
            continue;
        }

        let mut jobs: Vec<Job> = Vec::new();
        let mut vr: Vec<(Path, f64)> = Vec::new();
        let mut flat_clear: Option<strategy::vcarve::FlatClear<'_>> = None;
        let mut by_pass = false;
        let mut holes: Vec<[f64; 2]> = Vec::new();
        // the walls cut to size in a last pass (when the depth passes left some stock on them)
        let mut fin: Vec<Job> = Vec::new();
        if kind == "drill" {
            holes = strategy::drill::prepare_drill(&mine, &open, dia, [e.cur[0], e.cur[1]], &pre, &mut notes);
        } else if kind == "vcarve" {
            (vr, flat_clear) = strategy::vcarve::prepare_vcarve(data, &machine, o, k, &pre, &geo, &region, &ctx, dia, so, depth, ku, un, imp, &mut notes)?;
        } else if geo.cone && kind != "online" {
            by_pass = true;
            notes.push(tr_f("{pre}{label}: walls are sloped, with the top edge on the line.", &[("pre", &pre), ("label", &crate::i18n::tr_dyn(geo.shape.label()))]));
            if kind == "pocket" { notes.push(tr_f("{pre}a pocket cut with a cone tool has a ridged floor (try V-carve or a flat tool).", &[("pre", &pre)])); }
        } else {
            (jobs, fin) = strategy::profile::prepare_jobs(o, kind, tool, &geo, &ctx, &region, &closed, &open, rr, depth, fz_limited, ku, un, imp, &pre, &mut notes);
        }
        ctx.rev = (kind == "inside" || kind == "pocket" || kind == "vcarve") != (o.p.dir == "conv");
        // start points the user placed on the shapes: each profile ring begins at the one nearest to it
        if matches!(kind, "outside" | "inside" | "online") {
            let starts = start_points(data, o.id);
            let reach = rr * 1.5 + o.p.w_leave.unwrap_or(0.0).max(0.0) + 2.0;
            apply_starts(&mut jobs, &starts, reach, ctx.rev);
            apply_starts(&mut fin, &starts, reach, ctx.rev);
        }
        if if kind == "drill" { holes.is_empty() } else if kind == "vcarve" { vr.is_empty() } else { !by_pass && jobs.is_empty() } {
            // a pocket the main tool is too wide for is cut whole by its Corners tool, when it has one
            if kind == "pocket" && !by_pass && strategy::pocket::try_rest_fallback(&mut e, &mut ts, &mut notes, data, o, k, &pre, &ctx, &region, tool, dia, sz, ku, un) {
                any = true;
                continue;
            }
            notes.push(no_toolpath_reason(data, k, kind, tool, &region, &closed, ku, un).unwrap_or_else(|| tr_f("{pre}no toolpath (tool too large?).", &[("pre", &pre)])));
            continue;
        }
        if tabs_req && !tabs_on { notes.push(tr_f("{pre}tabs skipped: the tab height must be smaller than the cut depth.", &[("pre", &pre)])); }
        if tabs_on {
            if let Some(tp) = &o.p.tab_pts {
                let pts: Vec<[f64; 2]> = tp.iter().filter_map(|t| crate::shapes::tab_resolve(&data.loops, o.id, t).map(|r| r.0)).collect();
                assign_manual_tabs(&ctx, &mut jobs, &pts, &mut notes, &pre);
                assign_manual_tabs(&ctx, &mut fin, &pts, &mut Vec::new(), &pre);
            }
        }

        select_tool(&mut e, &mut ts, tool, sz, &num(fl(dia)), un);
        e.op_comment(format!("Operation {}: {}, tool {} {}{}", k + 1, kind, num(fl(dia)), un,
            if geo.cone { format!(", {} deg", num(if tool.angle != 0.0 { tool.angle } else { 60.0 })) } else { String::new() }));

        if kind == "drill" {
            strategy::drill::emit_drill(&mut e, data, &holes, &zs, z0, sz, plunge);
        } else if kind == "vcarve" {
            strategy::vcarve::emit_vcarve(&mut e, &mut ts, data, k, &vr, &mut flat_clear, ctx.rev, z0, sz, plunge, feed);
        } else if by_pass {
            strategy::profile::emit_by_pass(&mut e, &ctx, &geo, &region, &closed, &open, &zs);
        } else if kind == "pocket" {
            strategy::pocket::emit_pocket(&mut e, &mut ts, &mut notes, data, o, k, &ctx, &mut jobs, &mut fin, &region, &zs, &fz, tool);
        } else {
            strategy::profile::emit_profile(&mut e, &ctx, &mut jobs, &mut fin, &region, &zs, &fz, o.p.f_pass.is_some(), k);
        }
        if e.helix_skipped > 0 {
            notes.push(tr_f("{pre}helical entry skipped on {n} path(s): not enough room for the circle, so they enter as the Ramp in setting says.", &[("pre", &pre), ("n", &e.helix_skipped)]));
            e.helix_skipped = 0;
        }
        if e.lead_skipped > 0 {
            notes.push(tr_f("{pre}lead-in/out skipped on {n} path(s): not enough room for the arc.", &[("pre", &pre), ("n", &e.lead_skipped)]));
            e.lead_skipped = 0;
        }
        // a pause the operator asked for: lift, stop the spindle, wait; the next operation starts the spindle again
        op_pause(&mut e, &mut ts, o, k, sz);
        any = true;
    }
    e.end_op();
    if !any {
        // say why, operation by operation, when we know; the general advice only when nothing more specific is known
        let why: Vec<&String> = notes.iter().filter(|n| n.starts_with("Op ")).collect();
        return Err(if why.is_empty() { tr_f("No toolpath: attach closed shapes to an operation (or the tool is too large). {notes}", &[("notes", &notes.join(" "))]) }
            else { tr_f("No toolpath. {why}", &[("why", &why.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "))]) });
    }
    if ts.spun && e.manual_spindle { e.stop("Stop the spindle, then resume"); } else if ts.spun { e.ev.push(Event::SpindleOff); }
    // the park: X0 Y0, at the post's park height when it has one (`park_z`, work coordinates), never below the last lift
    let park_z = crate::post::number_prop(post, props, crate::post::PARK_Z).map(|pz| {
        let last = e.cur[2] + zt;
        if pz < last - 1e-9 {
            notes.push(tr_f("The post's park height (park_z = {z} mm) is below the last lift of the program: it parks at {last} mm instead.", &[("z", &num(pz)), ("last", &num(to_fixed(last, 3)))]));
        }
        pz.max(last)
    });
    e.ev.push(Event::ProgramEnd { park: Some(Xyz::new(Some(0.0), Some(0.0), park_z)) });
    // tool numbers and length offsets: the machine's rack, the tool's own number, or the order of first use (`toolnum`)
    let used: Vec<&Tool> = e.used.iter().collect();
    let nums = crate::toolnum::resolve(&used, &machine, caps.tool_numbers)?;
    for ev in e.ev.iter_mut() {
        if let Event::ToolChange { tool } = ev {
            if let Some(r) = e.used.iter().position(|t| t.id == tool.id).map(|i| nums[i]) {
                tool.number = r.number; tool.length_offset = Some(r.offset); tool.from = r.from;
            }
        }
    }
    if caps.tool_change == ToolChangeMode::Atc && !caps.length_offset && caps.tool_numbers == ToolNumbers::Required && used.len() > 1 {
        notes.push(tr("This post writes no length offsets (G43 H): every tool after the first relies on the controller's own tool length handling.").into());
    }
    let cut_len: f64 = e.moves.iter().filter(|m| m.cut).map(|m| ((m.to[0] - m.from[0]).powi(2) + (m.to[1] - m.from[1]).powi(2) + (m.to[2] - m.from[2]).powi(2)).sqrt()).sum();
    let program = Program {
        meta: Meta { units, wcs: caps.wcs_name(data.job.wcs), start_at, troch: std::mem::take(&mut e.troch) },
        events: std::mem::take(&mut e.ev),
    };
    // the text: arcs (the trochoidal loops always), the events, the machine's own start and end lines, line numbers
    let r = post.render(&program, &PostCtx { machine: &machine, props, safe_z: data.job.safe }).map_err(|e| e.to_string())?;
    if r.troch_arcs > 0 { notes.push(tr_f("Trochoidal loops written as {n} G2/G3 arcs: run an air cut first if this machine has not done arcs before.", &[("n", &r.troch_arcs)])); }
    if r.arcs > 0 { notes.push(tr_n(r.arcs as u64, "{n} arc written as G2/G3: shorter file; run an air cut first if this machine has not done arcs before.", "{n} arcs written as G2/G3: shorter file; run an air cut first if this machine has not done arcs before.")); }
    notes.extend(r.notes.iter().cloned());
    if r.start_lines > 0 || r.end_lines > 0 {
        notes.push(tr_f("{machine}: {start} and {end} of your own G-code added; the time estimate does not include any moves in them.", &[("machine", &machine.name),
            ("start", &tr_n(r.start_lines as u64, "{n} start line", "{n} start lines")), ("end", &tr_n(r.end_lines as u64, "{n} end line", "{n} end lines"))]));
    }
    let (lines, source, numbered) = (r.lines, r.source, r.numbered);
    let (extension, line_ending) = (r.extension, r.line_ending);
    if e.capped > 0 { notes.push(tr_n(e.capped as u64, "{n} cutting move asked for more than the machine's top speed on an axis; the time estimate holds it down to it, as the controller does.", "{n} cutting moves asked for more than the machine's top speed on an axis; the time estimate holds them down to it, as the controller does.")); }
    // last of all, the text itself is read back by a checker that shares nothing with the code above: its hazards are notes, and its
    // moves must be the program's (the cross-check), and on a tool changer its tool changes safe (the ATC checks); those stop the export
    notes.extend(read_back(&program, &lines, &source, numbered, post, props, units)?);
    // with an acceleration set, the moves take what the machine really needs (the waits for the spindle stay as they were)
    if let Some(m) = machine.motion() {
        let before: f64 = e.moves.iter().map(|mv| mv.dt).sum();
        let after = crate::motion::retime(&mut e.moves, &m, machine.tsc);
        e.time += after - before;
        e.tc = e.moves.iter().filter(|mv| mv.cut).map(|mv| mv.dt).sum();
    }
    Ok(Output { lines, source, program, moves: e.moves, time_min: e.time, cut_time_min: e.tc, cut_len_mm: cut_len, notes, tab_marks: e.marks, numbered, extension, line_ending, comments: caps.comments })
}

/// The final text read back by `verify` (which knows only the post's [`crate::verify::ReadBack`]): the hazards as notes, then the motion
/// cross-check against the program's events (`crosscheck`) and, for a tool-changer post, the ATC checks, all in one pass. A
/// cross-check or ATC failure is the error.
fn read_back(program: &Program, lines: &[String], source: &[Option<usize>], numbered: bool, post: &dyn Post, props: &std::collections::BTreeMap<String, PropValue>, units: Units) -> Result<Vec<String>, String> {
    let caps = post.caps();
    let mut rb = post.read_back(units);
    rb.numbered = numbered;
    let tools: Vec<&ToolRef> = program.events.iter().filter_map(|e| match e { Event::ToolChange { tool } => Some(&**tool), _ => None }).collect();
    rb.pens = tools.iter().filter(|t| t.shape == "pen").map(|t| t.number).collect();
    let mut cc = crate::crosscheck::Checker::new(&program.events, source, &rb, crate::crosscheck::Tol::new(&rb, units.factor()));
    let mut atc = (caps.tool_change == ToolChangeMode::Atc).then(|| crate::verify::AtcCheck::new(crate::verify::AtcExpect {
        stop_before_change: crate::post::bool_prop_of(post, props, crate::post::STOP_SPINDLE_BEFORE_TOOL_CHANGE),
        length_offset: caps.length_offset,
        tools: tools.iter().map(|t| (t.number, t.offset())).collect(),
    }));
    let trace = crate::verify::read(lines, &rb, &mut |f| { cc.fact(f); if let Some(a) = atc.as_mut() { a.fact(f); } });
    let machine_moves = cc.machine_moves;
    cc.finish()?;
    if let Some(a) = atc { a.finish()?; }
    let mut notes = trace.hazards;
    if machine_moves > 0 {
        notes.push(tr_n(machine_moves as u64, "The machine's own start or end code has {n} move: it is not checked against the toolpath; make sure it is safe.", "The machine's own start or end code has {n} moves: they are not checked against the toolpath; make sure they are safe."));
    }
    Ok(notes)
}

#[cfg(test)]
mod to_fixed_tests {
    use super::*;
    #[test]
    fn the_short_way_matches_the_long_way() {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        let mut vals: Vec<f64> = vec![0.125, 0.375, 2.5, -2.5, 1.005, 0.0005, 123.4565, -0.0049999, 0.0, -0.0, 1e14, 299.9995, 0.3, 4.35];
        for _ in 0..50_000 {
            let r = next();
            let mag = 10f64.powi((r % 9) as i32 - 3);
            let v = ((next() >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * 2.0 * mag;
            vals.push(v);
            // values on a grid of halves of the last kept digit, where the ties live
            vals.push(((next() % 2_000_000) as f64 - 1_000_000.0) / 2000.0);
        }
        for &v in &vals { for dec in 0..=5 {
            let (a, b) = (to_fixed(v, dec), to_fixed_exact(v, dec));
            assert!(a == b || (a == 0.0 && b == 0.0), "{v} to {dec} places: {a} vs {b}");
        } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use strategy::vcarve::{floor_left, floor_rings};
    #[test]
    fn the_finishing_pass_goes_full_depth_or_in_its_own_steps() {
        let zs = [-3.0, -6.0, -9.0];
        // by itself: the passes' depths, or the whole depth when the cut length is known and reaches it
        assert_eq!(finish_depths(&zs, 0.0, None), (zs.to_vec(), false));
        assert_eq!(finish_depths(&zs, 12.0, None), (vec![-9.0], false));
        assert_eq!(finish_depths(&zs, 8.0, None), (zs.to_vec(), false));
        // the whole depth at once
        assert_eq!(finish_depths(&zs, 0.0, Some(0.0)), (vec![-9.0], false));
        // even steps of at most 5 mm: two of 4.5
        assert_eq!(finish_depths(&zs, 0.0, Some(5.0)), (vec![-4.5, -9.0], false));
        // never deeper than the flutes reach: full depth asked with a 4 mm cut length is three steps of 3, and says so
        assert_eq!(finish_depths(&zs, 4.0, Some(0.0)), (vec![-3.0, -6.0, -9.0], true));
        assert_eq!(finish_depths(&[], 4.0, Some(0.0)), (vec![], false));
    }

    #[test]
    fn a_profile_finishing_pass_follows_its_depth_setting() {
        let mut d = crate::shapes::blank_project().data;
        d.loops.clear();
        d.loops.push(crate::shapes::new_rect([20.0, 20.0], [60.0, 50.0], 0.0, 1));
        d.ops.clear();
        let tool = d.tools.iter().find(|t| t.shape == "flat").unwrap().id.clone();
        let mut p = crate::shapes::default_op_params(&tool);
        p.kind = "outside".into(); p.depth = 9.0; p.pass_depth = Some(3.0); p.w_leave = Some(0.2); p.tabs = false;
        d.ops.push(crate::model::Operation { name: String::new(), id: 1, p });
        d.stock.t = 12.0;
        // the comment of the finishing pass, the deepest Z it reaches, and how long the program takes
        let finish = |d: &ProjectData| -> (String, f64, f64) {
            let out = generate(d, Units::Metric).unwrap();
            let at = out.lines.iter().position(|l| l.contains("finishing pass to size")).expect("a finishing pass");
            let deepest = out.lines[at..].iter().flat_map(|l| l.split_whitespace()).filter_map(|w| w.strip_prefix('Z')).filter_map(|v| v.parse::<f64>().ok()).fold(0.0_f64, f64::min);
            let t = out.timing(d.ops.len());
            (out.lines[at].clone(), deepest, t.ops.iter().map(|o| o.total()).sum())
        };
        let (c, z, t_auto) = finish(&d);
        assert!(c.ends_with("to size)") && z == -9.0, "by itself, cut length unknown: the depths of the passes, as before ({c}, {z})");
        d.ops[0].p.f_pass = Some(0.0);
        let (c, z, t_full) = finish(&d);
        assert!(c.contains("full depth") && z == -9.0, "{c}, {z}");
        d.ops[0].p.f_pass = Some(5.0);
        let (c, z, t_steps) = finish(&d);
        assert!(c.contains("2 steps") && z == -9.0, "{c}, {z}");
        assert!(t_full < t_steps && t_steps < t_auto, "fewer finishing steps save time: {t_full} {t_steps} {t_auto}");
    }
    #[test]
    fn the_floor_the_end_mill_cannot_reach_is_its_square_corners_and_narrow_parts() {
        let sq = |w: f64, h: f64| -> Path { vec![[0, 0], [(w * S) as i64, 0], [(w * S) as i64, (h * S) as i64], [0, (h * S) as i64]].into_iter().map(|p| [p[0], p[1]]).collect() };
        // a 10 mm square floor, a 3 mm end mill: only the four corners are out of its reach (r² (1 - π/4) each)
        let left = floor_left(&[sq(10.0, 10.0)], 1.5);
        let a: f64 = left.iter().map(|p| clip::area(p).abs()).sum::<f64>() / (S * S);
        assert!((a - 4.0 * 1.5 * 1.5 * (1.0 - std::f64::consts::FRAC_PI_4)).abs() < 0.1, "{a}");
        // a 2 mm wide strip is too narrow for it: all of it is left for the V-bit
        let left = floor_left(&[sq(20.0, 2.0)], 1.5);
        let a: f64 = left.iter().map(|p| clip::area(p).abs()).sum::<f64>() / (S * S);
        assert!((a - 40.0).abs() < 0.5, "{a}");
        // the V-bit's rings for it stay inside the piece, at the floor's depth
        let rings = floor_rings(&left, 0.3, -2.5);
        assert!(!rings.is_empty() && rings.iter().all(|(_, z)| *z == -2.5));
    }
    #[test]
    fn to_fixed_matches_javascript() {
        assert_eq!(to_fixed(0.0625, 3), 0.063); // exact tie rounds up, like JS
        assert_eq!(to_fixed(2.5, 0), 3.0);
        assert_eq!(to_fixed(-0.0005, 3), -0.001);
        assert_eq!(to_fixed(1.005, 2), 1.0); // 1.005 is really 1.00499999999999989...
        assert_eq!(to_fixed(60.3535, 3), 60.353); // the double is 60.35349999..., so JS also gives 60.353
        assert_eq!(to_fixed(8.345, 2), 8.35); // 8.3450000000000006394..., rounds up
        assert_eq!(num(to_fixed(-0.0001, 3)), "0");
        assert_eq!(num(5.0), "5");
        assert_eq!(num(0.5), "0.5");
    }
    fn drill_project(depth: f64, pass: Option<f64>) -> ProjectData {
        let mut d = crate::shapes::blank_project().data;
        d.loops.clear();
        d.loops.push(crate::shapes::new_circle([100.0, 20.0], 1.5, 1));
        d.loops.push(crate::shapes::new_circle([10.0, 10.0], 1.5, 1));
        d.loops.push(crate::shapes::new_circle([12.0, 30.0], 1.5, 1));
        d.ops.clear();
        let mut p = crate::shapes::default_op_params(&d.tools[0].id);
        p.kind = "drill".into();
        p.depth = depth;
        p.pass_depth = pass;
        d.ops.push(Operation { name: String::new(), id: 1, p });
        d
    }

    #[test]
    fn drill_visits_each_hole_nearest_first_and_pecks() {
        let d = drill_project(6.0, Some(2.0));
        let o = generate(&d, Units::Metric).unwrap();
        // the nearest hole to the origin first, then the next closest, then the far one
        let plunges: Vec<[f64; 2]> = o.moves.iter().filter(|m| m.cut && m.to[2] < m.from[2]).map(|m| [m.to[0], m.to[1]]).collect();
        let mut order: Vec<[f64; 2]> = vec![];
        for p in plunges { if order.last() != Some(&p) { order.push(p); } }
        assert_eq!(order, vec![[10.0, 10.0], [12.0, 30.0], [100.0, 20.0]]);
        // 6 mm in 2 mm pecks = 3 plunges per hole, never any sideways cutting
        assert_eq!(o.moves.iter().filter(|m| m.cut).count(), 9);
        assert!(o.moves.iter().filter(|m| m.cut).all(|m| m.from[0] == m.to[0] && m.from[1] == m.to[1]));
        let bottom = o.moves.iter().map(|m| m.to[2]).fold(f64::MAX, f64::min);
        assert!((bottom + 6.0).abs() < 1e-9);
        assert!(o.gcode().contains("(Operation 1: drill"));
    }

    #[test]
    fn drill_points_are_drilled_where_they_are_and_other_operations_skip_them() {
        let mut d = drill_project(3.0, None);
        d.loops.clear();
        d.loops.push(crate::shapes::new_point([20.0, 20.0], 1));
        d.loops.push(crate::shapes::new_point([40.0, 25.0], 1));
        let o = generate(&d, Units::Metric).unwrap();
        let mut plunges: Vec<[f64; 2]> = o.moves.iter().filter(|m| m.cut && m.to[2] < m.from[2]).map(|m| [m.to[0], m.to[1]]).collect();
        plunges.dedup();
        assert_eq!(plunges.len(), 2);
        assert!((plunges[0][0] - 20.0).abs() < 1e-6 && (plunges[1][0] - 40.0).abs() < 1e-6);
        assert!(!o.notes.iter().any(|n| n.contains("not circles")), "{:?}", o.notes);
        // the same points under a pocket are ignored, with a note
        d.ops[0].p.kind = "pocket".into();
        let r = generate(&d, Units::Metric);
        if let Ok(o) = r { assert!(o.notes.iter().any(|n| n.contains("drill point")), "{:?}", o.notes); }
    }

    #[test]
    fn drill_in_one_go_when_the_peck_is_deep_enough() {
        let d = drill_project(3.0, Some(5.0));
        let o = generate(&d, Units::Metric).unwrap();
        assert_eq!(o.moves.iter().filter(|m| m.cut).count(), 3);
    }

    #[test]
    fn drill_warns_about_holes_wider_than_the_tool() {
        let mut d = drill_project(3.0, None);
        d.loops.push(crate::shapes::new_circle([50.0, 50.0], 10.0, 1));
        let o = generate(&d, Units::Metric).unwrap();
        assert!(o.notes.iter().any(|n| n.contains("wider than the tool")));
    }

    #[test]
    fn cone_radius_grows_with_depth() {
        let t = Tool { id: "t".into(), name: "v".into(), sys: "mm".into(), shape: "vbit".into(), angle: 90.0, flutes: 2, dia: 6.0, rpm: 1.0, feed: 1.0, plunge: 1.0, so: 40.0, pd: 1.0, notes: String::new(), tip: 0.0, arc: 0.0, concave: false, flute: 0.0, shank: 0.0, stick: 0.0, color: None, number: None, length_offset: None };
        let g = ToolGeo::new(&t);
        assert!((g.r_at(1.5) - 1.5).abs() < 1e-9);
        assert!((g.r_at(10.0) - 3.0).abs() < 1e-9);
        assert!((g.z_full - 3.0).abs() < 1e-9);
    }
}
