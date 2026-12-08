//! The explicit computational inputs of one operation: everything a [`super::strategy::Strategy`] may read, resolved once from the
//! (expanded, machine-held) project before any operation is prepared, and the only thing [`super::cache::OpKey`] is made from.
//!
//! A strategy never sees `ProjectData` or `Machine`: it gets an [`OpInput`], which holds the operation's own parameters, its shapes, its
//! tools, the few project and machine values a cut depends on ([`OpEnv`]) and, only for the kinds that read them, the relief model and
//! the library tools named in the "a smaller tool fits" advice. Because the key hashes these fields and nothing else, a value a strategy
//! reads cannot be missing from the key, and a value no strategy reads (a shape's name, the machine's rapid rate, an unrelated shape or
//! tool) cannot invalidate a cached operation. `tests/independence.rs`-style source checks in `toolpath::tests` keep strategies from
//! reaching back into the project.
pub use crate::model::Limits;
use crate::model::{LoopData, Machine, OpParams, ProjectData, Relief, Stock, Tool, Units};
use crate::opkind::OpKind;

/// The tools an operation references (after `Machine::hold`, before the operation's own custom feeds).
#[derive(Clone, Copy)]
pub struct OpTools<'a> {
    pub main: Option<&'a Tool>,
    pub second: Option<&'a Tool>,
    pub detail: Option<&'a Tool>,
}

/// The project and machine values every operation shares: the stock's size, the job's safe height and air-cut flag, the machine's limits.
/// Work zero, the WCS, the rapid rate and the post are the emitter's and the post's, never a strategy's.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct OpEnv {
    /// Stock width, height and thickness, mm.
    pub stock_w: f64,
    pub stock_h: f64,
    pub stock_t: f64,
    /// The job's safe height above Z0, mm.
    pub safe: f64,
    /// The old project-wide air-cut flag (every operation cuts in the air when it is set).
    pub air: bool,
    pub limits: Limits,
}

impl OpEnv {
    pub fn new(stock: &Stock, safe: f64, air: bool, machine: &Machine) -> Self {
        Self { stock_w: stock.w, stock_h: stock.h, stock_t: stock.t, safe, air, limits: machine.limits() }
    }
    pub fn of(data: &ProjectData, machine: &Machine) -> Self { Self::new(&data.stock, data.job.safe, data.job.air, machine) }
}

/// Everything a strategy reads for one operation. Built by [`resolve`]; [`super::cache::key_of`] hashes exactly these fields.
pub struct OpInput<'a> {
    /// The operation's index (its notes and comments say "Op k+1").
    pub k: usize,
    /// The operation's parameters with the preset link and the manual tab references cleared: the preset is only a name, and the tabs
    /// are given resolved in `manual_tabs` (a tab names its shape by id, which must never decide a cut).
    pub params: OpParams,
    /// Manual tabs, resolved to points on their shapes (mm). `None`: evenly spaced tabs; `Some(vec![])`: manual placement with no tab
    /// placed on a shape this operation cuts.
    pub manual_tabs: Option<Vec<[f64; 2]>>,
    /// The shapes this operation cuts, in project order.
    pub shapes: Vec<&'a LoopData>,
    pub tools: OpTools<'a>,
    /// For Pocket and Profile inside: the library tools of the main tool's kind (flat, ball…) with a diameter, in library order, for the
    /// "your … fits" advice when the tool is too wide. Empty for every other kind.
    pub alternatives: Vec<&'a Tool>,
    /// The relief model, for Relief and Photo operations only.
    pub relief: Option<&'a Relief>,
    pub env: OpEnv,
    pub units: Units,
}

/// The library tools the advice for a too-wide tool may name (see [`OpInput::alternatives`]).
fn alternatives<'a>(kind: OpKind, main: Option<&Tool>, library: &'a [Tool]) -> Vec<&'a Tool> {
    match main {
        Some(m) if matches!(kind, OpKind::Pocket | OpKind::Inside) => library.iter().filter(|t| t.shape == m.shape && t.dia > 0.0).collect(),
        _ => Vec::new(),
    }
}

/// Resolves operation `k` of `data` (already expanded by `expand::cutting`; tools already held or not, the key holds them either way).
/// `None` when there is no operation `k`.
pub fn resolve<'a>(data: &'a ProjectData, env: OpEnv, k: usize, units: Units) -> Option<OpInput<'a>> {
    let o = data.ops.get(k)?;
    let find = |id: &str| data.tools.iter().find(|t| t.id == id);
    let tools = OpTools { main: find(&o.p.tool), second: o.p.second_tool().and_then(find), detail: o.p.detail_tool().and_then(find) };
    let manual_tabs = o.p.tab_pts.as_ref().map(|tp| tp.iter().filter_map(|t| crate::shapes::tab_resolve(&data.loops, o.id, t).map(|r| r.0)).collect());
    let mut params = o.p.clone();
    params.preset = None;
    params.tab_pts = None;
    Some(OpInput {
        k,
        manual_tabs,
        shapes: data.loops.iter().filter(|l| l.uses_operation(o.id)).collect(),
        tools,
        alternatives: alternatives(o.p.kind, tools.main, &data.tools),
        relief: if matches!(o.p.kind, OpKind::Relief | OpKind::Photo) { data.relief.as_ref() } else { None },
        env,
        units,
        params,
    })
}

/// Resolves every operation of `data` once, in order (see [`resolve`]).
pub fn resolve_all(data: &ProjectData, env: OpEnv, units: Units) -> Vec<OpInput<'_>> {
    (0..data.ops.len()).filter_map(|k| resolve(data, env, k, units)).collect()
}

/// How deep a relief operation cuts: what was typed in, or else the model's height at its current size (never more than the stock is
/// thick). For the window, which has the whole project; a strategy reads the same from its [`OpInput`].
pub fn relief_depth(data: &ProjectData, p: &OpParams) -> f64 { super::strategy::relief::depth_of(data.relief.as_ref(), data.stock.t, p) }
