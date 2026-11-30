//! Per-operation strategies: each operation kind prepares position-free geometry and plans an `OpPath`.
use crate::model::{LoopData, Machine, Operation, ProjectData, Tool, Units};
use super::oppath::{Cancel, GenError, OpPath};
use super::TabMark;
use std::any::Any;
use std::sync::Arc;

pub(super) mod draw;
pub(super) mod drill;
pub(super) mod inlay;
pub(super) mod photo;
pub(super) mod pocket;
pub(super) mod profile;
pub(super) mod relief;
pub(super) mod vcarve;

/// The tools an operation references (after `Machine::hold`, before the operation's own custom feeds).
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct OpTools<'a> {
    pub main: Option<&'a Tool>,
    pub second: Option<&'a Tool>,
    pub detail: Option<&'a Tool>,
}

/// Everything a strategy reads for one operation.
#[allow(dead_code)]
pub struct OpInput<'a> {
    pub k: usize,
    pub op: &'a Operation,
    pub shapes: Vec<&'a LoopData>,
    pub tools: OpTools<'a>,
    pub data: &'a ProjectData,
    pub machine: &'a Machine,
    pub units: Units,
}

/// Expensive, position-free output of `Strategy::prepare` (later cached per operation key).
#[allow(dead_code)]
pub struct Prepared {
    pub notes: Vec<String>,
    pub inner: Arc<dyn Any + Send + Sync>,
}

/// Resolved tools (after custom feeds/speeds) for `Item::Tool { which, .. }`, paired with optional
/// fixed decimal count for the tool-change prompt diameter (`None` = output-unit default).
pub type ResolvedTools = [Option<(Tool, Option<usize>)>; 3];

/// Position-dependent output of `Strategy::plan`, ready for the emitter.
#[allow(dead_code)]
pub struct Planned {
    pub path: OpPath,
    pub tools: ResolvedTools,
    pub notes: Vec<String>,
    pub marks: Vec<TabMark>,
    pub lead_skipped: usize,
    pub helix_skipped: usize,
    /// True when the operation ran (not skipped for lacking shapes or geometry), matching `any` in `generate_with`.
    pub produced: bool,
}

impl Planned {
    pub(super) fn empty(from: [f64; 3]) -> Self {
        Self {
            path: OpPath { items: Vec::new(), end: from },
            tools: [None, None, None],
            notes: Vec::new(),
            marks: Vec::new(),
            lead_skipped: 0,
            helix_skipped: 0,
            produced: false,
        }
    }
}

#[allow(dead_code)]
pub trait Strategy: Send + Sync {
    /// The `OpParams.kind` values this strategy serves.
    fn kinds(&self) -> &'static [&'static str];
    /// Checks and expensive, position-free work (offsets, rings, rasters). Pure: same input gives same result on any thread.
    fn prepare(&self, input: &OpInput, cancel: &Cancel) -> Result<Prepared, GenError>;
    /// From where the tool is (`from`), plans the order, start points, cuts and dressups as an `OpPath`.
    fn plan(&self, prep: &Prepared, input: &OpInput, from: [f64; 3]) -> Result<Planned, GenError>;
}
