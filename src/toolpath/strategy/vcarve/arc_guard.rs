//! Per-arc post-fitting safety guard for V-carve operations (Workstream C).
//!
//! Validates every individual post-fitted `G2/G3` arc candidate on exact post-rounded coordinates
//! (metric or imperial) against:
//! 1. Continuous swept-cutter `Boundary` clearance (V-bit sharp cone or flat clearing end mill).
//! 2. Continuous prior-sweep tip axial stepdown (`<= pass_depth + 0.008 mm`).
//! 3. Sampled V-bit cone-flank stepdown (`<= pass_depth + 0.012 mm`) when deeper than `pass_depth`.
//!
//! Any individual arc that invalidates boundary, swept-stock, or axial-stepdown guarantees is
//! rejected locally so `post::engine` falls back to its original linear `G1` segments, while
//! every safe fitted arc is preserved.

use super::medial::Boundary;
use crate::post::{ArcCandidate, ArcGuard};
use crate::toolpath::ToolGeo;
use std::collections::HashMap;
use std::sync::Arc;

/// Per-operation V-carve geometry and tool data needed to validate post-fitted arcs.
pub(in crate::toolpath) struct VCarveOpArcCtx {
    pub(super) boundary: Arc<Boundary>,
    pub(super) geo: ToolGeo,
    pub(super) v_tool_id: String,
    pub(super) v_pass_depth: f64,
    pub(super) v_max_depth: f64,
    pub(super) flat_tool: Option<(String, f64, f64, f64)>, // (id, radius, pass_depth, wall_stock)
    pub(super) z0: f64,
}

#[derive(Clone, Copy)]
struct GuardTool {
    is_flat: bool,
    radius: f64,
    tan_half: f64,
    pass_depth: f64,
    wall_stock: f64,
}

#[derive(Clone, Copy)]
struct GuardSeg {
    a: [f64; 3],
    b: [f64; 3],
    tool: GuardTool,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl GuardSeg {
    fn new(a: [f64; 3], b: [f64; 3], tool: GuardTool) -> Self {
        let r = if tool.is_flat {
            tool.radius
        } else {
            ((-a[2]).max(-b[2]).max(0.0) * tool.tan_half).min(tool.radius)
        };
        Self {
            a,
            b,
            tool,
            lo: [a[0].min(b[0]) - r - 0.05, a[1].min(b[1]) - r - 0.05],
            hi: [a[0].max(b[0]) + r + 0.05, a[1].max(b[1]) + r + 0.05],
        }
    }

    /// Deepest Z (stock-relative `<= 0`) carved at `(x, y)` by this committed segment.
    #[inline]
    fn carved_z(&self, x: f64, y: f64) -> f64 {
        if x < self.lo[0] || x > self.hi[0] || y < self.lo[1] || y > self.hi[1] {
            return 0.0;
        }
        let dx = self.b[0] - self.a[0];
        let dy = self.b[1] - self.a[1];
        let dz = self.b[2] - self.a[2];
        let l2 = dx * dx + dy * dy;
        let t_xy = if l2 < 1e-12 {
            0.0
        } else {
            (((x - self.a[0]) * dx + (y - self.a[1]) * dy) / l2).clamp(0.0, 1.0)
        };
        if self.tool.is_flat {
            let d2 = (x - (self.a[0] + dx * t_xy)).powi(2) + (y - (self.a[1] + dy * t_xy)).powi(2);
            if d2 > self.tool.radius * self.tool.radius {
                return 0.0;
            }
            if dz.abs() < 1e-12 || l2 < 1e-12 {
                return self.a[2].min(self.b[2]).min(0.0);
            }
            let h = ((self.tool.radius * self.tool.radius - d2).max(0.0) / l2).sqrt();
            let t_low = if dz < 0.0 { (t_xy + h).min(1.0) } else { (t_xy - h).max(0.0) };
            return (self.a[2] + dz * t_low).min(0.0);
        }
        // Sharp V-bit cone: exact analytic minimum of z(t) + dist(p, seg(t)) / k on [0, 1].
        let eval = |t: f64| -> f64 {
            let z = self.a[2] + dz * t;
            if z >= 0.0 {
                return 0.0;
            }
            let d = (x - (self.a[0] + dx * t)).hypot(y - (self.a[1] + dy * t));
            if d > self.tool.radius {
                return 0.0;
            }
            (z + d / self.tool.tan_half).min(0.0)
        };
        let mut best = eval(0.0).min(eval(1.0)).min(eval(t_xy));
        if dz.abs() > 1e-12 && l2 > 1e-12 {
            let d_perp = (x - (self.a[0] + dx * t_xy)).hypot(y - (self.a[1] + dy * t_xy));
            let s_sq = l2 / (self.tool.tan_half * self.tool.tan_half) - dz * dz;
            if s_sq > 1e-12 {
                let dt = -dz * d_perp / (l2.sqrt() * s_sq.sqrt());
                let t_star = (t_xy + dt).clamp(0.0, 1.0);
                best = best.min(eval(t_star));
            }
        }
        best
    }
}

struct OpSweepIndex {
    cell: f64,
    segs: Vec<GuardSeg>,
    buckets: HashMap<(i32, i32), Vec<u32>>,
}

impl OpSweepIndex {
    fn new(cell: f64) -> Self {
        Self { cell: cell.clamp(2.0, 16.0), segs: Vec::new(), buckets: HashMap::new() }
    }

    fn push(&mut self, seg: GuardSeg) {
        if self.segs.len() >= 300_000 {
            return;
        }
        let id = self.segs.len() as u32;
        let ix0 = (seg.lo[0] / self.cell).floor() as i32;
        let ix1 = (seg.hi[0] / self.cell).floor() as i32;
        let iy0 = (seg.lo[1] / self.cell).floor() as i32;
        let iy1 = (seg.hi[1] / self.cell).floor() as i32;
        if ((ix1 - ix0 + 1).max(0) as i64 * (iy1 - iy0 + 1).max(0) as i64) > 256 {
            // Large bounding box: still store, insert clamped or skip bucket bloat.
            return;
        }
        self.segs.push(seg);
        for ix in ix0..=ix1 {
            for iy in iy0..=iy1 {
                self.buckets.entry((ix, iy)).or_default().push(id);
            }
        }
    }

    #[inline]
    fn carved_z(&self, x: f64, y: f64) -> f64 {
        let key = ((x / self.cell).floor() as i32, (y / self.cell).floor() as i32);
        let Some(ids) = self.buckets.get(&key) else { return 0.0 };
        let mut best = 0.0_f64;
        for &id in ids {
            best = best.min(self.segs[id as usize].carved_z(x, y));
        }
        best
    }
}

/// Linearize a 2D circular arc (matching `replay.rs` chord sagitta `<= 0.005 mm`).
fn sample_arc_points(start: [f64; 2], end: [f64; 2], center: [f64; 2], cw: bool) -> Option<Vec<[f64; 2]>> {
    let r0 = (start[0] - center[0]).hypot(start[1] - center[1]);
    let r1 = (end[0] - center[0]).hypot(end[1] - center[1]);
    if !(r0.is_finite() && r1.is_finite() && r0 > 1e-6 && r1 > 1e-6) {
        return None;
    }
    let a0 = (start[1] - center[1]).atan2(start[0] - center[0]);
    let a1 = (end[1] - center[1]).atan2(end[0] - center[0]);
    let mut sweep = a1 - a0;
    if cw {
        if sweep >= 0.0 {
            sweep -= std::f64::consts::TAU;
        }
    } else if sweep <= 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let rad = 0.5 * (r0 + r1);
    let max_step = if rad > 0.005 {
        2.0 * (1.0 - 0.005 / rad).clamp(-1.0, 1.0).acos()
    } else {
        0.5
    };
    let steps = (sweep.abs() / max_step.max(0.01)).ceil().clamp(2.0, 256.0) as usize;
    let mut pts = Vec::with_capacity(steps + 1);
    pts.push(start);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let ang = a0 + sweep * t;
        let r = r0 + (r1 - r0) * t;
        pts.push([center[0] + r * ang.cos(), center[1] + r * ang.sin()]);
    }
    pts.push(end);
    Some(pts)
}

/// Concrete `ArcGuard` validating every post-fitted arc in V-carve operations against
/// continuous boundary clearance, swept-stock tip stepdown, and V-bit cone-flank stepdown.
pub(in crate::toolpath) struct VCarveArcGuard {
    ox: f64,
    oy: f64,
    zt: f64,
    ops: Vec<Option<VCarveOpArcCtx>>,
    indices: Vec<Option<OpSweepIndex>>,
}

impl VCarveArcGuard {
    pub(in crate::toolpath) fn new(ox: f64, oy: f64, zt: f64, ops: Vec<Option<VCarveOpArcCtx>>) -> Self {
        let indices = ops
            .iter()
            .map(|o| {
                o.as_ref().map(|ctx| {
                    let cell = ctx
                        .flat_tool
                        .as_ref()
                        .map_or(ctx.geo.r, |ft| ft.1.max(ctx.geo.r))
                        .clamp(3.0, 16.0);
                    OpSweepIndex::new(cell)
                })
            })
            .collect();
        Self { ox, oy, zt, ops, indices }
    }

    fn resolve_tool(ctx: &VCarveOpArcCtx, tool_id: &str) -> Option<GuardTool> {
        if let Some((ref fid, rad, pd, ws)) = ctx.flat_tool {
            if tool_id == fid {
                return Some(GuardTool {
                    is_flat: true,
                    radius: rad,
                    tan_half: ctx.geo.tn,
                    pass_depth: pd,
                    wall_stock: ws,
                });
            }
        }
        if tool_id == ctx.v_tool_id && ctx.geo.cone && ctx.geo.rt == 0.0 {
            return Some(GuardTool {
                is_flat: false,
                radius: ctx.geo.r,
                tan_half: ctx.geo.tn,
                pass_depth: ctx.v_pass_depth,
                wall_stock: 0.0,
            });
        }
        None
    }

    #[inline]
    fn to_stock(&self, p: [f64; 3], z0: f64) -> [f64; 3] {
        [p[0] + self.ox, p[1] + self.oy, (p[2] - self.zt) - z0]
    }
}

const FLANK_DIRS: [[f64; 2]; 8] = [
    [1.0, 0.0],
    [std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2],
    [0.0, 1.0],
    [-std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2],
    [-1.0, 0.0],
    [-std::f64::consts::FRAC_1_SQRT_2, -std::f64::consts::FRAC_1_SQRT_2],
    [0.0, -1.0],
    [std::f64::consts::FRAC_1_SQRT_2, -std::f64::consts::FRAC_1_SQRT_2],
];

impl ArcGuard for VCarveArcGuard {
    fn observe_linear(&mut self, op: Option<usize>, tool_id: &str, from_work: [f64; 3], to_work: [f64; 3]) {
        let Some(op_idx) = op else { return };
        let Some(Some(ctx)) = self.ops.get(op_idx) else { return };
        let Some(tool) = Self::resolve_tool(ctx, tool_id) else { return };
        let a = self.to_stock(from_work, ctx.z0);
        let b = self.to_stock(to_work, ctx.z0);
        if a[2] >= -1e-9 && b[2] >= -1e-9 {
            return;
        }
        if let Some(Some(idx)) = self.indices.get_mut(op_idx) {
            idx.push(GuardSeg::new(a, b, tool));
        }
    }

    fn accept_arc(&mut self, cand: &ArcCandidate<'_>) -> bool {
        let Some(op_idx) = cand.op else { return true };
        let Some(Some(ctx)) = self.ops.get(op_idx) else { return true };
        let Some(tool) = Self::resolve_tool(ctx, cand.tool_id) else { return true };
        let z = (cand.z_work_mm - self.zt) - ctx.z0;
        if z >= -1e-9 {
            return true;
        }
        let d = -z;
        // On sharp-cone V-bit non-final roughing passes (`d < v_max_depth`), an arc bowing away
        // from its linear chords by `sag` shifts the carved cone vertically by `sag / tan(theta/2)`,
        // leaving extra axial stock for the deeper pass below. Final-depth passes have no deeper
        // pass underneath and are directly verified against boundary clearance and prior-sweep
        // tip + flank engagement below.
        if !tool.is_flat {
            let has_deeper_pass = d + 1e-3 < ctx.v_max_depth;
            let max_allowed_sag = if has_deeper_pass {
                (0.009 * tool.tan_half).clamp(0.002, 0.012)
            } else {
                0.015
            };
            if cand.max_chord_sagitta_mm > max_allowed_sag {
                return false;
            }
        }
        let start = [cand.start_work_mm[0] + self.ox, cand.start_work_mm[1] + self.oy];
        let end = [cand.end_work_mm[0] + self.ox, cand.end_work_mm[1] + self.oy];
        let center = [cand.center_work_mm[0] + self.ox, cand.center_work_mm[1] + self.oy];
        let Some(pts) = sample_arc_points(start, end, center, cand.cw) else {
            return false;
        };

        // 1. Validate continuous boundary clearance along every linearized arc chord without
        //    double-counting `MARGIN` (points already have `MARGIN = 0.006 mm` reserved for
        //    post rounding and arc chords; `permits_cone` verifies exact wall clearance >= req_r).
        let req_r = if tool.is_flat {
            tool.radius + d * tool.tan_half + tool.wall_stock
        } else {
            ctx.geo.r_at(d)
        };
        for w in pts.windows(2) {
            if !ctx.boundary.permits_cone(w[0], w[1], req_r, req_r) {
                return false;
            }
        }

        // 2. Validate continuous prior-sweep tip and V-bit flank axial engagement along the arc.
        let Some(Some(idx)) = self.indices.get(op_idx) else { return false };
        let step_tol = 0.008;
        let flank_tol = 0.012;
        let r_surf = if tool.is_flat {
            tool.radius
        } else {
            (d * tool.tan_half).min(tool.radius)
        };
        for w in pts.windows(2) {
            let seg_len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let sub = (seg_len / 0.15).ceil().max(1.0) as usize;
            for i in 0..=sub {
                let t = i as f64 / sub as f64;
                let x = w[0][0] + (w[1][0] - w[0][0]) * t;
                let y = w[0][1] + (w[1][1] - w[0][1]) * t;
                let prev_z = idx.carved_z(x, y);
                let fresh = (prev_z - z).max(0.0);
                if fresh > tool.pass_depth + step_tol {
                    return false;
                }
                if !tool.is_flat && d > tool.pass_depth + step_tol {
                    for frac in [0.5_f64, 0.85_f64] {
                        let rho = r_surf * frac;
                        let z_cone = z + rho / tool.tan_half;
                        if z_cone >= -tool.pass_depth - step_tol {
                            continue;
                        }
                        for [ca, sa] in FLANK_DIRS {
                            let prev_f = idx.carved_z(x + rho * ca, y + rho * sa);
                            if (prev_f - z_cone) > tool.pass_depth + flank_tol {
                                return false;
                            }
                        }
                    }
                }
            }
        }

        // Accepted: commit the linearized arc chords to prior-sweep evidence in execution order.
        if let Some(Some(idx_mut)) = self.indices.get_mut(op_idx) {
            for w in pts.windows(2) {
                idx_mut.push(GuardSeg::new([w[0][0], w[0][1], z], [w[1][0], w[1][1], z], tool));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tool;
    use crate::toolpath::strategy::vcarve::medial::Boundary;
    use crate::toolpath::ToolGeo;

    fn test_circle_ctx(pass_depth: f64, max_depth: f64) -> VCarveOpArcCtx {
        let n = 64;
        let r = 10.0;
        let pts: Vec<[i64; 2]> = (0..n)
            .map(|i| {
                let a = i as f64 * std::f64::consts::TAU / n as f64;
                [((20.0 + r * a.cos()) * crate::toolpath::geom::S).round() as i64, ((20.0 + r * a.sin()) * crate::toolpath::geom::S).round() as i64]
            })
            .collect();
        let boundary = std::sync::Arc::new(Boundary::new(&[pts]));
        let tool = Tool {
            id: "v60".into(),
            name: "60 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 60.0,
            flutes: 2,
            dia: 12.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: pass_depth,
            notes: String::new(),
            tip: 0.0,
            arc: 0.0,
            concave: false,
            flute: 10.0,
            shank: 6.0,
            stick: 25.0,
            color: None,
            number: None,
            length_offset: None,
        };
        let geo = ToolGeo::new(&tool);
        VCarveOpArcCtx {
            boundary,
            geo,
            v_tool_id: "v60".into(),
            v_pass_depth: pass_depth,
            v_max_depth: max_depth,
            flat_tool: None,
            z0: 0.0,
        }
    }

    #[test]
    fn arc_guard_rejects_excessive_sagitta_boundary_violation_and_missing_prior_pass() {
        let ctx = test_circle_ctx(1.0, 2.0);
        let mut guard = VCarveArcGuard::new(0.0, 0.0, 0.0, vec![Some(ctx)]);

        // 1. Multi-pass V-bit arc with excessive chord sagitta (0.025 mm > 0.009 * tan(30)) is rejected.
        let r = 5.0;
        let start = [20.0 + r, 20.0];
        let end = [20.0, 20.0 + r];
        let center = [20.0, 20.0];
        let bad_sag = ArcCandidate {
            op: Some(0),
            tool_id: "v60",
            start_work_mm: start,
            end_work_mm: end,
            center_work_mm: center,
            z_work_mm: -0.9,
            cw: false,
            max_chord_sagitta_mm: 0.025,
        };
        assert!(!guard.accept_arc(&bad_sag), "excessive multi-pass sagitta must fall back to linear");

        // 2. Safe Pass 1 arc (depth 0.9 <= pass_depth 1.0, inside circle, tight sagitta 0.003 mm) is accepted.
        let ok_pass1 = ArcCandidate { max_chord_sagitta_mm: 0.003, ..bad_sag };
        assert!(guard.accept_arc(&ok_pass1), "valid Pass 1 arc inside boundary must be accepted");

        // 3. Pass 2 arc at z = -1.8 right on top of Pass 1's committed arc is accepted (fresh = 0.9 <= 1.0).
        let ok_pass2 = ArcCandidate { z_work_mm: -1.8, ..ok_pass1 };
        assert!(guard.accept_arc(&ok_pass2), "Pass 2 arc backed by Pass 1 committed sweep must be accepted");

        // 4. Pass 2 arc on the OPPOSITE quadrant (no prior Pass 1 sweep -> fresh = 1.8 > 1.0) is rejected.
        let unbacked_pass2 = ArcCandidate {
            start_work_mm: [20.0 - r, 20.0],
            end_work_mm: [20.0, 20.0 - r],
            z_work_mm: -1.8,
            ..ok_pass1
        };
        assert!(!guard.accept_arc(&unbacked_pass2), "deep arc without prior swept stock must be rejected");

        // 5. Arc bowing outside the circle boundary (r = 9.8, cone radius at d=0.9 is ~0.52 > 0.2 clearance) is rejected.
        let outside = ArcCandidate {
            start_work_mm: [29.8, 20.0],
            end_work_mm: [20.0, 29.8],
            z_work_mm: -0.9,
            ..ok_pass1
        };
        assert!(!guard.accept_arc(&outside), "arc violating cone-to-wall clearance must be rejected");
    }
}
