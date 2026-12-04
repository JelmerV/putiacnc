//! `MachiningContext`: everything a strategy may know about the job, resolved and typed. No `ProjectData`, no post, no strings to
//! parse. Built once per operation by the core (`MachiningContext::for_operation` in the real crate; by hand in tests).
use crate::strategy::StrategyError;
use crate::toolpath::ToolRole;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// `Tool.shape` as a type (today a string parsed in several places).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolShape { Flat, Ball, Bull, VBit, Engrave, Taper, Arc, Pen }

impl ToolShape {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "flat" => Self::Flat, "ball" => Self::Ball, "bull" => Self::Bull, "vbit" => Self::VBit, "engrave" => Self::Engrave,
            "taper" => Self::Taper, "arc" => Self::Arc, "pen" => Self::Pen, _ => return None,
        })
    }
    pub fn is_cone(self) -> bool { matches!(self, Self::VBit | Self::Engrave | Self::Taper) }
}

/// A tool as a strategy sees it: geometry, plus the feeds after the operation's custom values and the machine's limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub id: String,
    pub shape: ToolShape,
    pub dia: f64,
    /// Included angle of a cone, degrees.
    pub angle: f64,
    pub tip_radius: f64,
    /// Flute length, mm; 0 = unknown.
    pub flute: f64,
    /// Stepover, % of the diameter.
    pub stepover: f64,
    pub pass_depth: f64,
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
}

impl ToolSpec {
    /// From the stored tool. `None` for a shape this build does not know (refused with a message by the caller).
    pub fn from_model(t: &putiacnc_core::model::Tool) -> Option<Self> {
        Some(ToolSpec {
            id: t.id.clone(), shape: ToolShape::parse(&t.shape)?, dia: t.dia, angle: if t.angle != 0.0 { t.angle } else { 60.0 },
            tip_radius: t.tip, flute: t.flute, stepover: t.so, pass_depth: t.pd, feed: t.feed, plunge: t.plunge, rpm: t.rpm,
        })
    }
    fn half_tan(&self) -> f64 { (self.angle.clamp(10.0, 150.0).to_radians() / 2.0).tan() }
    /// Depth at which a sharp cone cuts a groove of half-width `r`.
    pub fn depth_for_radius(&self, r: f64) -> f64 { r.max(0.0) / self.half_tan() }
    /// Depth at which the cone reaches its full diameter.
    pub fn full_depth(&self) -> f64 { self.depth_for_radius(self.dia / 2.0) }
}

#[derive(Debug, Clone, Default)]
pub struct ToolSet {
    pub primary: Option<ToolSpec>,
    pub secondary: Option<ToolSpec>,
    pub detail: Option<ToolSpec>,
}

impl ToolSet {
    pub fn get(&self, role: ToolRole) -> Option<&ToolSpec> {
        match role { ToolRole::Primary => self.primary.as_ref(), ToolRole::Secondary => self.secondary.as_ref(), ToolRole::Detail => self.detail.as_ref() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CutDirection { #[default] Climb, Conventional }

/// Stock as a box: X and Y from the lower-left corner, Z = 0 at the top.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StockBox { pub w: f64, pub h: f64, pub t: f64 }

/// Heights above the stock top. The air-cut lift is not here: `lower` adds it, so no strategy can forget it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Heights { pub safe: f64, pub hop: f64 }

/// Set from another thread to stop a long generation (the GUI's newer edit). Strategies call `ctx.check_cancel()?` in long loops.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) { self.0.store(true, Ordering::Relaxed) }
    pub fn is_cancelled(&self) -> bool { self.0.load(Ordering::Relaxed) }
}

#[derive(Debug, Clone)]
pub struct MachiningContext {
    pub op_index: usize,
    pub stock: StockBox,
    pub heights: Heights,
    /// Final depth below the stock top, mm (> 0).
    pub depth: f64,
    /// Depth per pass, after the operation's override.
    pub pass_depth: f64,
    pub tools: ToolSet,
    pub direction: CutDirection,
    /// Chord tolerance for curves, mm.
    pub tolerance: f64,
    pub cancel: CancelToken,
}

impl MachiningContext {
    pub fn tool(&self, role: ToolRole) -> Result<&ToolSpec, StrategyError> { self.tools.get(role).ok_or(StrategyError::MissingTool(role)) }

    /// Depths of the passes, evenly split, deepest last (as `toolpath.rs` computes `zs` today).
    pub fn z_levels(&self) -> Result<Vec<f64>, StrategyError> {
        if !(self.depth > 0.0 && self.pass_depth > 0.0) { return Err(StrategyError::BadParam { key: "depth", why: "depth and pass depth must be above 0" }); }
        let n = (self.depth / self.pass_depth - 1e-9).ceil() as usize;
        if n > 5000 { return Err(StrategyError::BadParam { key: "passD", why: "more than 5000 passes" }); }
        Ok((1..=n).map(|i| -self.depth * i as f64 / n as f64).collect())
    }

    pub fn check_cancel(&self) -> Result<(), StrategyError> { if self.cancel.is_cancelled() { Err(StrategyError::Cancelled) } else { Ok(()) } }
}
