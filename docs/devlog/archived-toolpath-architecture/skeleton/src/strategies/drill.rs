//! Peck drilling at drill points and at the centre of closed shapes.
use crate::context::{MachiningContext, ToolShape};
use crate::diag::{Arg, Diagnostics};
use crate::geom::GeometrySet;
use crate::strategy::{GeometryNeeds, ParamField, ParamKind, StrategyDescriptor, StrategyError, ToolRequirement, ToolpathStrategy};
use crate::toolpath::{ToolRole, Toolpath, ToolpathBuilder};
use serde::{Deserialize, Serialize};

pub struct Drill;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DrillParams {
    /// Seconds at the bottom of each hole; none = no dwell.
    #[serde(default, rename = "drillDwell", skip_serializing_if = "Option::is_none")]
    pub dwell: Option<f64>,
}

static DESCRIPTOR: StrategyDescriptor = StrategyDescriptor {
    id: "drill",
    label: "Drill",
    geometry: GeometryNeeds { closed: true, open: false, points: true },
    tools: &[ToolRequirement { role: ToolRole::Primary, accepts: &[ToolShape::Flat, ToolShape::Ball, ToolShape::VBit, ToolShape::Engrave], required: true }],
    params: &[ParamField { key: "drillDwell", label: "Dwell", help: "Seconds at the bottom of each hole", kind: ParamKind::Length { min: 0.0, max: 10.0 }, optional: true }],
};

impl ToolpathStrategy for Drill {
    type Params = DrillParams;

    fn descriptor(&self) -> &'static StrategyDescriptor { &DESCRIPTOR }

    fn plan(&self, ctx: &MachiningContext, geom: &GeometrySet, p: &DrillParams, diag: &mut Diagnostics) -> Result<Toolpath, StrategyError> {
        let mut holes = geom.points.clone();
        for s in &geom.closed {
            let pts = s.contour.flatten(ctx.tolerance);
            let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
            for q in &pts { for i in 0..2 { lo[i] = lo[i].min(q[i]); hi[i] = hi[i].max(q[i]); } }
            holes.push([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
        }
        if holes.is_empty() { return Err(StrategyError::NothingToCut); }
        if !geom.open.is_empty() { diag.info(ctx.op_index, "op.open_paths_skipped", [("n", Arg::Count(geom.open.len() as u64))]); }
        let zs = ctx.z_levels()?;
        let hop = ctx.heights.hop;
        let mut b = ToolpathBuilder::default();
        b.pass(ToolRole::Primary, 1);
        for (i, h) in holes.iter().enumerate() {
            ctx.check_cancel()?;
            if i == 0 { b.retract(); } else { b.hop(hop); }
            b.rapid_xy(*h);
            for (k, &z) in zs.iter().enumerate() {
                b.plunge(z);
                if k + 1 < zs.len() { b.hop(hop); b.hop(z + 0.25); }
            }
            if let Some(s) = p.dwell.filter(|s| *s > 0.0) { b.dwell(s); }
            b.hop(hop);
        }
        Ok(b.finish())
    }
}
