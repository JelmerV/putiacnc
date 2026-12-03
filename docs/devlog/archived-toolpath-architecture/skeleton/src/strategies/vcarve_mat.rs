//! V-carve along the medial axis: the tool centre follows the centre line of the shape and its depth follows the radius of the
//! largest circle that fits there (depth = r / tan(half angle)). One continuous cut per branch, instead of today's terraced
//! rings 0.3 mm apart (`toolpath.rs`, `kind == "vcarve"`).
//!
//! The medial axis itself comes from a `MedialAxis` provider, so the kernel can be swapped (a segment Voronoi diagram such as
//! `boostvoronoi`, or a test fixture) without touching the strategy.
use crate::context::{MachiningContext, ToolShape};
use crate::diag::{Arg, Diagnostics};
use crate::geom::{Contour, GeometrySet, P2};
use crate::strategy::{GeometryNeeds, ParamField, ParamKind, StrategyDescriptor, StrategyError, ToolRequirement, ToolpathStrategy};
use crate::toolpath::{ToolRole, Toolpath, ToolpathBuilder};
use serde::{Deserialize, Serialize};

/// A point of the medial axis and the radius of the largest circle inside the shape centred there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisPoint { pub p: P2, pub r: f64 }

/// The medial axis of an even-odd region as branches (polylines with a radius at each point), radii in mm.
pub trait MedialAxis: Send + Sync + 'static {
    fn branches(&self, region: &[Contour], tolerance: f64) -> Result<Vec<Vec<AxisPoint>>, String>;
}

pub struct VCarveMat<M: MedialAxis> { pub axis: M }

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VCarveMatParams {
    /// Flat floor depth, mm (the same key as today's V-carve): the cut never goes deeper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat: Option<f64>,
}

static DESCRIPTOR: StrategyDescriptor = StrategyDescriptor {
    id: "vcarve_mat",
    label: "V-carve (centre line)",
    geometry: GeometryNeeds { closed: true, open: false, points: false },
    tools: &[
        ToolRequirement { role: ToolRole::Primary, accepts: &[ToolShape::VBit, ToolShape::Engrave, ToolShape::Taper], required: true },
        ToolRequirement { role: ToolRole::Secondary, accepts: &[ToolShape::Flat], required: false },
    ],
    params: &[ParamField { key: "flat", label: "Flat depth", help: "Depth of a flat floor; the V-bit carves the sloped edges down to it", kind: ParamKind::Length { min: 0.0, max: 100.0 }, optional: true }],
};

impl<M: MedialAxis> ToolpathStrategy for VCarveMat<M> {
    type Params = VCarveMatParams;

    fn descriptor(&self) -> &'static StrategyDescriptor { &DESCRIPTOR }

    fn plan(&self, ctx: &MachiningContext, geom: &GeometrySet, p: &VCarveMatParams, diag: &mut Diagnostics) -> Result<Toolpath, StrategyError> {
        if geom.closed.is_empty() { return Err(StrategyError::NothingToCut); }
        let tool = ctx.tool(ToolRole::Primary)?;
        let mut zmax = ctx.depth.min(tool.full_depth());
        if ctx.depth > tool.full_depth() + 1e-6 { diag.warn(ctx.op_index, "vcarve.depth_capped", [("depth", Arg::Length(zmax))]); }
        if let Some(f) = p.flat.filter(|f| *f > 1e-6) { zmax = zmax.min(f); }
        let region: Vec<Contour> = geom.closed.iter().map(|s| s.contour.clone()).collect();
        let mut branches = self.axis.branches(&region, ctx.tolerance).map_err(StrategyError::Geometry)?;
        branches.retain(|b| b.len() >= 2 && b.iter().any(|q| q.r > 1e-6));
        if branches.is_empty() { return Err(StrategyError::NothingToCut); }
        // a floor wider than the V-bit reaches at the flat depth is left for a flat end mill (a second pass, `ToolRole::Secondary`)
        let r_flat = zmax * (tool.angle.clamp(10.0, 150.0).to_radians() / 2.0).tan();
        if p.flat.is_some() && branches.iter().flatten().any(|q| q.r > r_flat + ctx.tolerance) && ctx.tools.secondary.is_none() {
            diag.warn(ctx.op_index, "vcarve.floor_not_cleared", [("width", Arg::Length(2.0 * r_flat))]);
        }
        let z = |r: f64| -tool.depth_for_radius(r).min(zmax);
        let mut b = ToolpathBuilder::default();
        // where the tool is after a branch: a branch that starts there (a junction of the axis, same radius, same depth) is cut on
        // without lifting
        let mut at: Option<[f64; 3]> = None;
        for (i, br) in order_nearest(branches, [0.0, 0.0]).into_iter().enumerate() {
            ctx.check_cancel()?;
            b.pass(ToolRole::Primary, i as u32 + 1);
            let start = [br[0].p[0], br[0].p[1], z(br[0].r)];
            let joined = at.is_some_and(|a| (0..3).all(|k| (a[k] - start[k]).abs() <= ctx.tolerance));
            if !joined {
                if i == 0 { b.retract(); } else { b.hop(ctx.heights.hop); }
                b.rapid_xy(br[0].p).plunge(start[2]);
            }
            for q in &br[1..] { b.cut([q.p[0], q.p[1], z(q.r)]); }
            let end = br[br.len() - 1];
            at = Some([end.p[0], end.p[1], z(end.r)]);
        }
        Ok(b.finish())
    }
}

/// Branches in nearest-first order, each turned to start at its end nearer the tool.
fn order_nearest(mut left: Vec<Vec<AxisPoint>>, mut at: P2) -> Vec<Vec<AxisPoint>> {
    let d2 = |a: P2, b: P2| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let (i, rev) = left.iter().enumerate()
            .flat_map(|(i, b)| [(i, false, d2(at, b[0].p)), (i, true, d2(at, b[b.len() - 1].p))])
            .min_by(|a, b| a.2.total_cmp(&b.2)).map(|(i, rev, _)| (i, rev)).expect("not empty");
        let mut br = left.swap_remove(i);
        if rev { br.reverse(); }
        at = br[br.len() - 1].p;
        out.push(br);
    }
    out
}
