//! The standard output of a strategy: tool-centre motion, grouped in passes, with symbolic heights and feeds.
//!
//! Symbolic, so that one place (`lower`) decides what is common to every strategy: the air-cut lift, feeds after custom values and
//! machine limits, tool changes, which axes a move writes, the modal feed, the time estimate.
use crate::geom::P2;
use serde::{Deserialize, Serialize};

/// Which of the operation's tools cuts a pass. Replaces `Move.alt` / `Move.det` and the fixed three slots per operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ToolRole { Primary, Secondary, Detail }

/// A feed by meaning; `lower` turns it into mm/min with the tool's values.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum FeedClass {
    Cut,
    Plunge,
    /// A fraction of the cutting feed (corner slow-down).
    Scaled(f64),
}

/// A height. `At` is relative to the stock top (negative = in the material). `lower` adds the air-cut lift to both.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Z { Clear, At(f64) }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// A rapid. XY and Z are separate steps: the strategy decides the order (up, across, down).
    Rapid { xy: Option<P2>, z: Option<Z> },
    /// Straight down (or up) on Z alone at the plunge feed, `z` relative to the stock top.
    Plunge { z: f64 },
    /// A straight cut to `to` (`to[2]` relative to the stock top).
    Feed { to: [f64; 3], feed: FeedClass },
    /// A circular cut in the XY plane (a helix when Z changes).
    Arc { to: [f64; 3], center: P2, cw: bool, feed: FeedClass },
    Dwell { seconds: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pass {
    pub tool: ToolRole,
    /// 1-based pass number shown in the G-code comment and the 3D preview; 0 = approach.
    pub number: u32,
    /// The levelling lap of the last pass.
    pub lap: bool,
    pub steps: Vec<Step>,
}

/// Where a holding tab is left uncut, for the drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabMark { pub mid: P2, pub dir: P2 }

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Toolpath {
    pub passes: Vec<Pass>,
    pub tab_marks: Vec<TabMark>,
}

impl Toolpath {
    pub fn is_empty(&self) -> bool { self.passes.iter().all(|p| p.steps.is_empty()) }
    pub fn append(&mut self, other: Toolpath) {
        self.passes.extend(other.passes);
        self.tab_marks.extend(other.tab_marks);
    }
}

/// Builds a `Toolpath` with the same verbs the emitter has today (`Em::rapid` / `Em::feed`), so existing generator code moves over
/// by replacing `&mut Em` with `&mut ToolpathBuilder`.
#[derive(Debug, Default)]
pub struct ToolpathBuilder { tp: Toolpath }

impl ToolpathBuilder {
    pub fn pass(&mut self, tool: ToolRole, number: u32) -> &mut Self {
        self.tp.passes.push(Pass { tool, number, lap: false, steps: vec![] });
        self
    }
    fn steps(&mut self) -> &mut Vec<Step> {
        if self.tp.passes.is_empty() { self.pass(ToolRole::Primary, 0); }
        &mut self.tp.passes.last_mut().expect("a pass").steps
    }
    pub fn retract(&mut self) -> &mut Self { self.steps().push(Step::Rapid { xy: None, z: Some(Z::Clear) }); self }
    pub fn hop(&mut self, above_top: f64) -> &mut Self { self.steps().push(Step::Rapid { xy: None, z: Some(Z::At(above_top)) }); self }
    pub fn rapid_xy(&mut self, p: P2) -> &mut Self { self.steps().push(Step::Rapid { xy: Some(p), z: None }); self }
    pub fn plunge(&mut self, z: f64) -> &mut Self { self.steps().push(Step::Plunge { z }); self }
    pub fn cut(&mut self, to: [f64; 3]) -> &mut Self { self.steps().push(Step::Feed { to, feed: FeedClass::Cut }); self }
    pub fn dwell(&mut self, seconds: f64) -> &mut Self { self.steps().push(Step::Dwell { seconds }); self }
    pub fn tab(&mut self, mid: P2, dir: P2) -> &mut Self { self.tp.tab_marks.push(TabMark { mid, dir }); self }
    pub fn finish(self) -> Toolpath { self.tp }
}
