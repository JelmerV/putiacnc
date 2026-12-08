//! Toolpath and G-code generation. This is a direct port of the browser app's `build()`
//! so the two produce the same output for the same project.
use crate::i18n::{tr, tr_f, tr_n};
use crate::model::*;
use crate::program::{CommentKind, Event, Meta, Program, ToolRef, Xyz};
use crate::post::{DwellUnit, Post, PostCtx, PropValue, SpindleCtl, ToolChangeMode, ToolNumbers};
pub use crate::post::{number_lines, stop_message};

pub mod cache;
mod dressup;
mod emit;
mod geom;
pub mod input;
pub mod note;
pub mod oppath;
mod plan;
mod strategy;

pub use cache::{op_key, op_keys, Cache, CacheStats, OpKey};
pub use note::{Note, NoteCode, NoteLevel};
pub use oppath::{Cancel, GenError};
pub use plan::finish_depths;
pub use input::relief_depth;
pub use strategy::STRATEGIES;
pub(crate) use emit::{zero_offsets, zero_text};
pub(crate) use geom::inside_eo;
use emit::{Em, ToolSt};
use input::{OpEnv, OpInput};

/// A tool's name as the G-code writes it in a comment: plain ASCII, no brackets (the posts' `comment` filter).
pub(crate) fn tool_label(name: &str) -> String { crate::post::text::comment_text(name) }

// the move record lives in `moves` because the replay builds it too, and the replay shares no code with this module
pub use crate::moves::Move;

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
pub use note::no_shapes_note;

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
    pub notes: Vec<Note>,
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
        crate::persist::write_atomic(&p, self.program_text().as_bytes())?;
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
fn custom_tool(cf: &CustomFeeds, tool: &Tool, limits: &crate::model::Limits, notes: &mut Vec<String>, pre: &str, which: &str) -> Tool {
    let asked = cf.apply(tool);
    let what = limits.hold_text(&asked);
    if !what.is_empty() {
        let who = if which.is_empty() { String::new() } else { format!(" ({which})") };
        notes.push(tr_f("⚠ {pre}Custom feeds and speeds{who} held to the machine's limits: {what}.", &[("pre", &pre), ("who", &who), ("what", &what)])); // the sign first, like every warning note
    }
    limits.hold(&asked)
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

fn gen_err_string(e: GenError) -> String {
    match e {
        GenError::Failed(s) => s,
        GenError::Cancelled => "Cancelled".into(),
    }
}

/// The program for a project, written with its machine's post (`post::for_machine`: the built-in the machine copy names, or the
/// machine's own package that the copy carries) and the machine's property values (`Machine.post_props`). A machine whose own post
/// is missing or does not load is the error.
pub fn generate(data: &ProjectData, units: Units) -> Result<Output, String> {
    generate_cached(data, units, &Cache::new(), &Cancel::never()).map_err(gen_err_string)
}

/// Like [`generate`], reusing `cache` across edits and honouring `cancel`.
pub fn generate_cached(data: &ProjectData, units: Units, cache: &Cache, cancel: &Cancel) -> Result<Output, GenError> {
    let mut m = data.machine.clone().unwrap_or_default();
    crate::machines::normalize(&mut m);
    let post = crate::post::for_machine(&m).map_err(GenError::Failed)?;
    generate_cached_with(data, units, &*post, &m.post_props, cache, cancel)
}

/// `generate` with a given post and its property values (`PostCtx.props`), whatever the machine copy names: for tests and test posts.
pub fn generate_with(data: &ProjectData, units: Units, post: &dyn Post, props: &std::collections::BTreeMap<String, PropValue>) -> Result<Output, String> {
    generate_cached_with(data, units, post, props, &Cache::new(), &Cancel::never()).map_err(gen_err_string)
}

/// Like [`generate_with`], reusing `cache` across edits, preparing cache misses in parallel, and honouring `cancel`.
pub fn generate_cached_with(
    data: &ProjectData,
    units: Units,
    post: &dyn Post,
    props: &std::collections::BTreeMap<String, PropValue>,
    cache: &Cache,
    cancel: &Cancel,
) -> Result<Output, GenError> {
    // an inlay on a repeated Part or live array has no one placement: refused before anything is expanded
    if let Some(e) = crate::parts::inlay_conflicts(data).into_iter().next() { return Err(GenError::Failed(e)); }
    let expanded = crate::expand::cutting(data);
    let data = expanded.as_ref();
    sanity(data).map_err(GenError::Failed)?;
    if cancel.is_cancelled() { return Err(GenError::Cancelled); }
    let ku = units.factor();
    let un = units.name();
    let imp = units == Units::Imperial;
    let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
    let st = &data.stock;
    let mut machine = data.machine.clone().unwrap_or_default();
    // a speed or time factor of zero would make the time infinite
    crate::machines::normalize(&mut machine);
    if imp && !post.writes_inches() { return Err(GenError::Failed(crate::post::inch_refused(post, &machine))); }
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
    let mut e = Em { ev: vec![], cur: [ox, oy, sz_init], lf: None, time: 0.0, tc: 0.0, pn: 0, oi: 0, lap: false, pw: None, troch: vec![], moves: vec![], last_ev: 0, alt: false, det: false, ox, oy, zt, ku, imp, rap: machine.rapid, tsc: machine.tsc, spin: if manual_spindle || caps.dwell == DwellUnit::None { 0.0 } else { machine.spin_up_s() }, rates: machine.rates(), capped: 0, manual_spindle, atc: caps.tool_change_halts(),
                    length_offset: caps.length_offset, rearm: false, stop_prop: crate::post::bool_prop_of(post, props, crate::post::STOP_SPINDLE_BEFORE_TOOL_CHANGE),
                    change_z: crate::post::number_prop(post, props, crate::post::PARK_Z).filter(|_| caps.tool_change_halts()).map(|pz| pz - zt), used: vec![], known: [false; 2] };
    let mut notes: Vec<Note> = limit_notes.into_iter().map(|t| Note::warning(t).code(NoteCode::MachineLimits)).collect();
    let mut marks: Vec<TabMark> = Vec::new();

    if !crate::checks::shapes_outside_stock(data).is_empty() {
        notes.push(Note::warning(tr("⚠ Shapes extend beyond the stock.")).code(NoteCode::OutsideStock));
    }
    if data.loops.iter().any(|l| !data.ops.iter().any(|o| l.uses_operation(o.id))) { notes.push(Note::info(tr("Some shapes have no operation (not machined).")).code(NoteCode::NoOperation)); }
    if crate::checks::stock_exceeds_machine(st, &machine) {
        notes.push(Note::warning(tr_f("⚠ The stock is larger than the machine work area ({v} × {v2} × {v3} {un}).", &[("v", &num(fl(machine.x))), ("v2", &num(fl(machine.y))), ("v3", &num(fl(machine.z))), ("un", &un)])).code(NoteCode::StockExceedsMachine));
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

    // 1. Resolve inputs, keys and cache hits for every operation; prepare misses in parallel.
    let n_ops = data.ops.len();
    let mut inputs: Vec<OpInput<'_>> = Vec::with_capacity(n_ops);
    let mut keys: Vec<OpKey> = Vec::with_capacity(n_ops);
    let mut strats: Vec<Result<&'static dyn strategy::Strategy, String>> = Vec::with_capacity(n_ops);
    let mut preps: Vec<Option<Result<std::sync::Arc<strategy::Prepared>, GenError>>> = (0..n_ops).map(|_| None).collect();
    let mut misses: Vec<(usize, OpKey, &'static dyn strategy::Strategy)> = Vec::new();

    // every operation's inputs are resolved once, from the expanded and machine-held project; the key is a hash of exactly these
    let env = OpEnv::of(data, &machine);
    for (k, o) in data.ops.iter().enumerate() {
        let strat = strategy::find(o.p.kind, k);
        let Some(input) = input::resolve(data, env, k, units) else { return Err(GenError::Failed(format!("operation {} was not resolved", k + 1))) };
        let key = cache::key_of(&input);
        match strat {
            Ok(s) => {
                if let Some(hit) = cache.get_prep(key) {
                    preps[k] = Some(Ok(hit));
                } else {
                    misses.push((k, key, s));
                }
            }
            Err(ref msg) => {
                preps[k] = Some(Err(GenError::Failed(msg.clone())));
            }
        }
        inputs.push(input);
        keys.push(key);
        strats.push(strat);
    }

    if misses.len() == 1 {
        let (k, key, strat) = misses[0];
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        cache.record_prep_run();
        let r = strat.prepare(&inputs[k], cancel).map(std::sync::Arc::new);
        if let Ok(ref p) = r { cache.insert_prep(key, std::sync::Arc::clone(p)); }
        preps[k] = Some(r);
    } else if misses.len() > 1 {
        use rayon::prelude::*;
        let computed: Vec<(usize, Result<std::sync::Arc<strategy::Prepared>, GenError>)> = misses.par_iter().map(|&(k, key, strat)| {
            if cancel.is_cancelled() { return (k, Err(GenError::Cancelled)); }
            cache.record_prep_run();
            let r = strat.prepare(&inputs[k], cancel).map(std::sync::Arc::new);
            // finished prepares stay in the cache even when another op cancels or fails
            if let Ok(ref p) = r { cache.insert_prep(key, std::sync::Arc::clone(p)); }
            (k, r)
        }).collect();
        for (k, r) in computed { preps[k] = Some(r); }
    }
    if cancel.is_cancelled() { return Err(GenError::Cancelled); }

    // 2. Plan (memoised by `(key, from)`) and emit in operation order.
    for (k, o) in data.ops.iter().enumerate() {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        e.end_op();
        e.ev.push(Event::OperationStart { index: k, name: o.p.kind.to_string() });
        e.oi = k;
        let pre = format!("Op {}: ", k + 1);
        let strat = strats[k].as_ref().copied().map_err(|s| GenError::Failed(s.clone()))?;
        // every slot is filled above (a cache hit, a miss, or the strategy's own error), so an empty one means the
        // caller asked for an operation that was never resolved; report that instead of panicking on it
        let Some(prep) = preps[k].take() else { return Err(GenError::Failed(format!("operation {} was not prepared", k + 1))) };
        let prep = prep?;
        let key = keys[k];
        let from = e.cur;
        let planned = if let Some(hit) = cache.get_plan(key, from) {
            hit
        } else {
            cache.record_plan_run();
            let p = std::sync::Arc::new(strat.plan(&prep, &inputs[k], from)?);
            cache.insert_plan(key, from, std::sync::Arc::clone(&p));
            p
        };
        notes.extend(prep.notes.iter().chain(&planned.notes).map(|t| Note::of_op(k, t.clone())));
        if planned.helix_skipped > 0 {
            notes.push(Note::info(tr_f("{pre}helical entry skipped on {n} path(s): not enough room for the circle, so they enter as the Ramp in setting says.", &[("pre", &pre), ("n", &planned.helix_skipped)])).op(k));
        }
        if planned.lead_skipped > 0 {
            notes.push(Note::info(tr_f("{pre}lead-in/out skipped on {n} path(s): not enough room for the arc.", &[("pre", &pre), ("n", &planned.lead_skipped)])).op(k));
        }
        marks.extend(planned.marks.iter().cloned());
        e.emit_op(&mut ts, &planned.path, &planned.tools);
        debug_assert_eq!(planned.path.end, e.cur, "OpPath.end diverged from Em.cur on op {} ({})", k + 1, o.p.kind);
        if planned.produced { any = true; }
    }
    e.end_op();
    if cancel.is_cancelled() { return Err(GenError::Cancelled); }
    if !any {
        // say why, operation by operation, when we know; the general advice only when nothing more specific is known
        let why: Vec<&str> = notes.iter().filter(|n| n.starts_with("Op ")).map(|n| n.text.as_str()).collect();
        let all: Vec<&str> = notes.iter().map(|n| n.text.as_str()).collect();
        return Err(GenError::Failed(if why.is_empty() { tr_f("No toolpath: attach closed shapes to an operation (or the tool is too large). {notes}", &[("notes", &all.join(" "))]) }
            else { tr_f("No toolpath. {why}", &[("why", &why.join(" "))]) }));
    }
    if ts.spun && e.manual_spindle { e.stop("Stop the spindle, then resume"); } else if ts.spun { e.ev.push(Event::SpindleOff); }
    // the park: X0 Y0, at the post's park height when it has one (`park_z`, work coordinates), never below the last lift
    let park_z = crate::post::number_prop(post, props, crate::post::PARK_Z).map(|pz| {
        let last = e.cur[2] + zt;
        if pz < last - 1e-9 {
            notes.push(Note::info(tr_f("The post's park height (park_z = {z} mm) is below the last lift of the program: it parks at {last} mm instead.", &[("z", &num(pz)), ("last", &num(to_fixed(last, 3)))])));
        }
        pz.max(last)
    });
    e.ev.push(Event::ProgramEnd { park: Some(Xyz::new(Some(0.0), Some(0.0), park_z)) });
    // tool numbers and length offsets: the machine's rack, the tool's own number, or the order of first use (`toolnum`)
    let used: Vec<&Tool> = e.used.iter().collect();
    let nums = crate::toolnum::resolve(&used, &machine, caps.tool_numbers).map_err(GenError::Failed)?;
    for ev in e.ev.iter_mut() {
        if let Event::ToolChange { tool } = ev {
            if let Some(r) = e.used.iter().position(|t| t.id == tool.id).map(|i| nums[i]) {
                tool.number = r.number; tool.length_offset = Some(r.offset); tool.from = r.from;
            }
        }
    }
    if caps.tool_change == ToolChangeMode::Atc && !caps.length_offset && caps.tool_numbers == ToolNumbers::Required && used.len() > 1 {
        notes.push(Note::info(tr("This post writes no length offsets (G43 H): every tool after the first relies on the controller's own tool length handling.")));
    }
    let cut_len: f64 = e.moves.iter().filter(|m| m.cut).map(|m| ((m.to[0] - m.from[0]).powi(2) + (m.to[1] - m.from[1]).powi(2) + (m.to[2] - m.from[2]).powi(2)).sqrt()).sum();
    let program = Program {
        meta: Meta { units, wcs: caps.wcs_name(data.job.wcs), start_at, troch: std::mem::take(&mut e.troch) },
        events: std::mem::take(&mut e.ev),
    };
    if cancel.is_cancelled() { return Err(GenError::Cancelled); }
    // the text: arcs (the trochoidal loops always), the events, the machine's own start and end lines, line numbers
    let r = post.render(&program, &PostCtx { machine: &machine, props, safe_z: data.job.safe }).map_err(|e| GenError::Failed(e.to_string()))?;
    if r.troch_arcs > 0 { notes.push(Note::info(tr_f("Trochoidal loops written as {n} G2/G3 arcs: run an air cut first if this machine has not done arcs before.", &[("n", &r.troch_arcs)]))); }
    if r.arcs > 0 { notes.push(Note::info(tr_n(r.arcs as u64, "{n} arc written as G2/G3: shorter file; run an air cut first if this machine has not done arcs before.", "{n} arcs written as G2/G3: shorter file; run an air cut first if this machine has not done arcs before."))); }
    notes.extend(r.notes.iter().map(|t| Note::signed(t.clone())));
    if r.start_lines > 0 || r.end_lines > 0 {
        notes.push(Note::info(tr_f("{machine}: {start} and {end} of your own G-code added; the time estimate does not include any moves in them.", &[("machine", &machine.name),
            ("start", &tr_n(r.start_lines as u64, "{n} start line", "{n} start lines")), ("end", &tr_n(r.end_lines as u64, "{n} end line", "{n} end lines"))])));
    }
    let (lines, source, numbered) = (r.lines, r.source, r.numbered);
    let (extension, line_ending) = (r.extension, r.line_ending);
    if e.capped > 0 { notes.push(Note::info(tr_n(e.capped as u64, "{n} cutting move asked for more than the machine's top speed on an axis; the time estimate holds it down to it, as the controller does.", "{n} cutting moves asked for more than the machine's top speed on an axis; the time estimate holds them down to it, as the controller does."))); }
    if cancel.is_cancelled() { return Err(GenError::Cancelled); }
    // last of all, the text itself is read back by a checker that shares nothing with the code above: its hazards are notes, and its
    // moves must be the program's (the cross-check), and on a tool changer its tool changes safe (the ATC checks); those stop the export
    notes.extend(read_back(&program, &lines, &source, numbered, post, props, units).map_err(GenError::Failed)?.into_iter().map(Note::signed));
    // with an acceleration set, the moves take what the machine really needs (the waits for the spindle stay as they were)
    if let Some(m) = machine.motion() {
        let before: f64 = e.moves.iter().map(|mv| mv.dt).sum();
        let after = crate::motion::retime(&mut e.moves, &m, machine.tsc);
        e.time += after - before;
        e.tc = e.moves.iter().filter(|mv| mv.cut).map(|mv| mv.dt).sum();
    }
    Ok(Output { lines, source, program, moves: e.moves, time_min: e.time, cut_time_min: e.tc, cut_len_mm: cut_len, notes, tab_marks: marks, numbered, extension, line_ending, comments: caps.comments })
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
        p.kind = crate::opkind::OpKind::Outside; p.depth = 9.0; p.pass_depth = Some(3.0); p.w_leave = Some(0.2); p.tabs = false;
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
        p.kind = crate::opkind::OpKind::Drill;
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
        d.ops[0].p.kind = crate::opkind::OpKind::Pocket;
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

    #[test]
    fn every_op_kind_has_exactly_one_strategy() {
        let mut seen = std::collections::HashSet::new();
        for s in STRATEGIES {
            assert!(!s.kinds().is_empty(), "a strategy must declare at least one kind");
            for &k in s.kinds() {
                assert!(seen.insert(k), "duplicate strategy registration for kind {k:?}");
            }
        }
        for kind in crate::opkind::OpKind::ALL {
            let matches: Vec<_> = STRATEGIES.iter().filter(|s| s.kinds().contains(&kind)).collect();
            assert_eq!(matches.len(), 1, "crate::opkind::OpKind::{kind:?} matched {} strategies", matches.len());
            assert_eq!(matches[0].settings(kind), crate::opkind::settings(kind), "a strategy reads the settings its card shows");
        }
        assert_eq!(seen.len(), crate::opkind::OpKind::ALL.len(), "STRATEGIES and crate::opkind::OpKind::ALL must cover the exact same kinds");
    }

    #[test]
    fn unknown_operation_kind_is_refused_with_its_name() {
        // an unknown kind never reaches the generator: the project is refused as it loads, naming the operation and the kind
        let mut f = crate::shapes::blank_project();
        f.data.loops.push(crate::shapes::new_rect([10.0, 10.0], [40.0, 30.0], 0.0, 1));
        let tool = f.data.tools[0].id.clone();
        for id in 1..=3 { f.data.ops.push(crate::model::Operation { name: String::new(), id, p: crate::shapes::default_op_params(&tool) }); }
        let json = crate::save_project(&f).unwrap();
        // the third operation's type
        let at = json.match_indices("\"type\":\"outside\"").nth(2).map(|(i, _)| i).unwrap();
        let json = format!("{}\"type\":\"spiral\"{}", &json[..at], &json[at + "\"type\":\"outside\"".len()..]);
        let err = crate::load_project(&json).map(|_| ()).expect_err("unknown operation kind must be refused");
        assert_eq!(err, "Operation 3 has an unknown type \"spiral\".");
    }

    #[test]
    fn strategies_and_dressups_do_not_import_post_events_or_emitter() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/toolpath");
        let mut files: Vec<std::path::PathBuf> = vec![root.join("plan.rs")];
        for dir in ["strategy", "dressup"] {
            let d = root.join(dir);
            if d.is_dir() {
                for ent in std::fs::read_dir(&d).expect("read dir") {
                    let p = ent.expect("dir entry").path();
                    if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                        files.push(p);
                    }
                }
            }
        }
        let forbidden = ["crate::post", "crate::program::Event", "emit::Em", "super::emit", "super::super::emit"];
        let mut bad = Vec::new();
        for f in files {
            let src = std::fs::read_to_string(&f).expect("read source");
            for (i, line) in src.lines().enumerate() {
                let t = line.trim();
                if t.starts_with("//") { continue; }
                if t.starts_with("use ") || t.starts_with("pub use ") || t.starts_with("pub(") && t.contains(" use ") {
                    for &pat in &forbidden {
                        if t.contains(pat) {
                            bad.push(format!("{}:{}: forbidden import `{pat}` in `{t}`", f.display(), i + 1));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "dependency boundary violations:\n{}", bad.join("\n"));
    }

    /// Strategies, dressups and the planning helpers read only their resolved [`OpInput`]: no path back to the whole project or the
    /// machine, whose other values are not in the operation's cache key.
    #[test]
    fn strategies_read_only_their_resolved_inputs() {
        fn rs_files(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for ent in std::fs::read_dir(d).expect("read dir") {
                let p = ent.expect("dir entry").path();
                if p.is_dir() { rs_files(&p, out); } else if p.extension().and_then(|e| e.to_str()) == Some("rs") { out.push(p); }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/toolpath");
        let mut files = vec![root.join("plan.rs"), root.join("geom.rs"), root.join("oppath.rs")];
        rs_files(&root.join("strategy"), &mut files);
        rs_files(&root.join("dressup"), &mut files);
        let forbidden = ["ProjectData", "Machine", "input.data", "input.machine", "Document", "crate::expand", "crate::parts"];
        let mut bad = Vec::new();
        for f in &files {
            let src = std::fs::read_to_string(f).expect("read source");
            // the unit tests below a module may build a whole project to drive it
            let code = src.split("#[cfg(test)]").next().unwrap_or("");
            for (i, line) in code.lines().enumerate() {
                let t = line.trim();
                if t.starts_with("//") { continue; }
                for &pat in &forbidden {
                    let hit = t.match_indices(pat).any(|(at, _)| {
                        let before = t[..at].chars().next_back();
                        let after = t[at + pat.len()..].chars().next();
                        !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && !after.is_some_and(|c| c.is_alphanumeric() || c == '_')
                    });
                    if hit { bad.push(format!("{}:{}: `{pat}` in `{t}`", f.display(), i + 1)); }
                }
            }
        }
        assert!(files.len() > 15, "the strategy and dressup sources were not found: {files:?}");
        assert!(bad.is_empty(), "a strategy reaches past its OpInput (pass the value through toolpath::input and its key instead):\n{}", bad.join("\n"));
    }

    #[test]
    fn dressups_never_read_operation_kinds() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/toolpath/dressup");
        let mut bad = Vec::new();
        let forbidden = [
            "OpParams", ".p.kind",
            "\"outside\"", "\"inside\"", "\"online\"", "\"pocket\"",
            "\"vcarve\"", "\"drill\"", "\"inlay\"", "\"plug\"",
            "\"relief\"", "\"photo\"", "\"draw\"",
        ];
        for ent in std::fs::read_dir(&dir).expect("read dressup dir") {
            let p = ent.expect("dir entry").path();
            if p.extension().and_then(|e| e.to_str()) != Some("rs") { continue; }
            let src = std::fs::read_to_string(&p).expect("read source");
            for (i, line) in src.lines().enumerate() {
                let t = line.trim();
                if t.starts_with("//") { continue; }
                for &pat in &forbidden {
                    if t.contains(pat) {
                        bad.push(format!("{}:{}: dressup must read Role, not operation kind `{pat}`: `{t}`", p.display(), i + 1));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "dressup kind-coupling violations:\n{}", bad.join("\n"));
    }

    #[test]
    fn oppath_end_matches_emitter_position_across_ops_and_posts() {
        let verify_project = |data: &ProjectData, units: Units, post: &dyn Post, props: &std::collections::BTreeMap<String, PropValue>| {
            let mut machine = data.machine.clone().unwrap_or_default();
            crate::machines::normalize(&mut machine);
            let st = &data.stock;
            let sz_init = data.job.safe + if data.job.air { 10.0 } else { 0.0 };
            let (ox, oy) = zero_offsets(st);
            let zt = if st.zm == "top" { 0.0 } else { st.t - st.zh };
            let caps = post.caps();
            let manual_spindle = caps.spindle == SpindleCtl::Manual;
            let ku = units.factor();
            let imp = units == Units::Imperial;
            let mut e = Em {
                ev: vec![], cur: [ox, oy, sz_init], lf: None, time: 0.0, tc: 0.0, pn: 0, oi: 0, lap: false, pw: None, troch: vec![], moves: vec![], last_ev: 0, alt: false, det: false, ox, oy, zt, ku, imp,
                rap: machine.rapid, tsc: machine.tsc, spin: if manual_spindle || caps.dwell == DwellUnit::None { 0.0 } else { machine.spin_up_s() }, rates: machine.rates(), capped: 0, manual_spindle,
                atc: caps.tool_change_halts(), length_offset: caps.length_offset, rearm: false,
                stop_prop: crate::post::bool_prop_of(post, props, crate::post::STOP_SPINDLE_BEFORE_TOOL_CHANGE),
                change_z: crate::post::number_prop(post, props, crate::post::PARK_Z).filter(|_| caps.tool_change_halts()).map(|pz| pz - zt),
                used: vec![], known: [false; 2],
            };
            let mut ts = ToolSt::default();
            let cancel = Cancel::never();
            for (k, o) in data.ops.iter().enumerate() {
                e.oi = k;
                let strat = strategy::find(o.p.kind, k).expect("known kind");
                let input = input::resolve(data, OpEnv::of(data, &machine), k, units).expect("operation");
                let prep = strat.prepare(&input, &cancel).expect("prepare");
                let planned = strat.plan(&prep, &input, e.cur).expect("plan");
                e.emit_op(&mut ts, &planned.path, &planned.tools);
                assert_eq!(planned.path.end, e.cur, "OpPath.end != Em.cur on op {} ({}) post {}", k + 1, o.p.kind, post.name());
            }
        };

        let grbl = crate::post::for_machine(&Machine::default()).expect("grbl");
        let empty_props = std::collections::BTreeMap::new();
        for kind in [crate::sample::Kind::NamePlate, crate::sample::Kind::Box, crate::sample::Kind::Oval, crate::sample::Kind::Relief] {
            let mut p = crate::shapes::blank_project();
            crate::sample::fill_kind(&mut p.data, false, kind).expect("sample");
            verify_project(&p.data, Units::Metric, &*grbl, &empty_props);
        }
        // Drill + pen + TX-35 with length_offset = true and park_z
        verify_project(&drill_project(3.0, None), Units::Metric, &*grbl, &empty_props);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let pen_json = std::fs::read_to_string(root.join("tests/data/hardware_pen_test.project.json")).expect("pen project");
        let pen: ProjectFile = serde_json::from_str(&pen_json).expect("parse pen");
        verify_project(&pen.data, Units::Metric, &*grbl, &empty_props);
        let tx_json = std::fs::read_to_string(root.join("tests/data/tx35_two_tools.project.json")).expect("tx35 project");
        let mut tx: ProjectFile = serde_json::from_str(&tx_json).expect("parse tx35");
        let (tx_machine, _) = crate::machines::read_folder(&root.join("examples/machines/tx35"), "tx35").expect("tx35 machine");
        let tx_post = crate::post::for_machine(&tx_machine).expect("tx35 post");
        tx.data.machine = Some(tx_machine.clone());
        verify_project(&tx.data, Units::Metric, &*tx_post, &tx_machine.post_props);
    }

    #[test]
    fn emit_op_records_trochoid_ranges_from_loop_moves() {
        use oppath::{MoveKind, PathBuilder};
        let tool = Tool { id: "t1".into(), name: "Flat 6".into(), sys: "mm".into(), shape: "flat".into(), angle: 0.0, flutes: 2, dia: 6.0, rpm: 12000.0, feed: 1000.0, plunge: 300.0, so: 40.0, pd: 3.0, notes: String::new(), tip: 0.0, arc: 0.0, concave: false, flute: 0.0, shank: 0.0, stick: 0.0, color: None, number: None, length_offset: None };
        let mut b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        b.tool(0, 5.0);
        b.rapid(Some(10.0), Some(10.0), None, MoveKind::Approach);
        b.feed(None, None, Some(-1.0), 300.0, MoveKind::Plunge);
        b.pn = 1;
        b.feed(Some(11.0), Some(10.0), Some(-1.0), 1000.0, MoveKind::Loop);
        b.feed(Some(12.0), Some(11.0), Some(-1.0), 1000.0, MoveKind::Loop);
        b.rapid(None, None, Some(5.0), MoveKind::Retract);
        let (path, ..) = b.finish();

        let mut e = Em {
            ev: vec![], cur: [0.0, 0.0, 5.0], lf: None, time: 0.0, tc: 0.0, pn: 0, oi: 0, lap: false, pw: None, troch: vec![], moves: vec![], last_ev: 0, alt: false, det: false, ox: 0.0, oy: 0.0, zt: 0.0, ku: 1.0, imp: false,
            rap: 3000.0, tsc: 1.0, spin: 0.0, rates: crate::motion::Rates::default(), capped: 0, manual_spindle: false, atc: false, length_offset: false, rearm: false, stop_prop: None, change_z: None, used: vec![], known: [false; 2],
        };
        let mut ts = ToolSt::default();
        e.emit_op(&mut ts, &path, &[Some((tool, None)), None, None]);
        assert_eq!(e.troch.len(), 1);
        let (from, to) = e.troch[0];
        assert!(from < to && to < e.ev.len(), "expected trochoid range before final retract: {:?}", e.troch);
        assert_eq!(path.end, e.cur);
    }
}
