//! Per-arc post-fitting safety guard for V-carve operations (Workstream C).
//!
//! Validates every individual post-fitted `G2/G3` arc candidate on exact post-rounded coordinates
//! (metric or imperial) against:
//! 1. Continuous swept-cutter `Boundary` clearance (V-bit sharp cone or flat clearing end mill).
//! 2. Continuous prior-sweep tip axial stepdown (`<= pass_depth + 0.008 mm`).
//! 3. Sampled V-bit cone-flank stepdown (`<= pass_depth + 0.012 mm`) when deeper than `pass_depth`.
//!
//! 4. Clamps (cutter/shank body and holder), holder stick-out against the stock, the shank below
//!    the flute length against the walls, and machine X/Y travel (or, with unknown travel, the
//!    stock footprint the job is mounted on).
//!
//! Every check is made on the arc itself, not on the linear moves it replaces: the arc is
//! linearised into chords and every bound is widened by the chords' deviation from the true arc
//! (`ArcChords::dev`, chord sagitta plus the start/end radius mismatch of the rounded centre).
//! Accepted arcs commit their chords to the prior-sweep evidence with that deviation as `slack`,
//! so evidence never claims removal outside the real cutter sweep.
//!
//! Any arc that cannot be proven (a check fails, the data needed is missing, or the per-arc or
//! per-program work budget would be exceeded) is rejected locally so `post::engine` falls back to
//! its original linear `G1` segments, while every proven arc is preserved.

use super::medial::Boundary;
use crate::checks::{self, Holder};
use crate::model::{Clamp, Tool};
use crate::post::{ArcCandidate, ArcGuard};
use crate::toolpath::input::PlanEnv;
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
    /// Obstacle data for the V-bit.
    pub(super) obstacles: ArcObstacles,
    /// Obstacle data for the flat clearing end mill (its own shank, flute and stick-out).
    pub(super) flat_obstacles: Option<ArcObstacles>,
}

/// The fixture, holder, shank and travel data an arc is checked against (stock frame, mm).
pub(in crate::toolpath) struct ArcObstacles {
    clamps: Vec<Clamp>,
    /// Holder of the V-bit, when the machine's holder check is on and its data is complete.
    holder: Option<Holder>,
    /// The holder check is on but its data is incomplete: no arc can be proven.
    holder_unknown: bool,
    /// Every clamp has finite, non-negative sizes.
    clamps_ok: bool,
    /// Cutter/shank body radius plus margin (clamp checks).
    body_r: f64,
    shank_r: f64,
    flute: f64,
    /// The X/Y region tool centres must stay in: machine travel when known, else the stock.
    reach: [f64; 2],
}

impl ArcObstacles {
    pub(in crate::toolpath) fn new(env: &PlanEnv, tool: &Tool) -> Self {
        let holder = match (env.holder_on, env.holder) {
            (true, Some(dia))
                if dia.is_finite() && dia > 0.0 && tool.stick.is_finite() && tool.stick > 0.0 =>
            {
                Some(Holder {
                    r: dia * 0.5 + ARC_XY_MARGIN,
                    stick: tool.stick,
                })
            }
            _ => None,
        };
        let clamps_ok = env.clamps.iter().all(|c| {
            [c.x, c.y, c.w, c.h, c.height].iter().all(|v| v.is_finite())
                && c.w >= 0.0
                && c.h >= 0.0
                && c.height >= 0.0
        });
        let shank_r = (tool.shank * 0.5).max(tool.dia * 0.5).max(0.0);
        // Known machine travel (the raw project machine, before defaults are filled in); else the
        // stock footprint, which every program must be able to reach.
        let travel = env
            .raw
            .filter(|raw| raw.travel[..2].iter().all(|v| v.is_finite() && *v > 0.0))
            .map(|_| [env.travel[0], env.travel[1]])
            .filter(|m| m.iter().all(|v| v.is_finite() && *v > 0.0));
        let reach = travel.unwrap_or([env.stock[0].max(0.0), env.stock[1].max(0.0)]);
        Self {
            clamps: env.clamps.clone(),
            holder,
            holder_unknown: env.holder_on && holder.is_none(),
            clamps_ok,
            body_r: shank_r + ARC_XY_MARGIN,
            shank_r,
            flute: if tool.flute.is_finite() && tool.flute > 0.0 {
                tool.flute
            } else {
                0.0
            },
            reach,
        }
    }
}

/// XY clearance margin for clamp, holder and shank checks (as `stock::XY_CLEAR_MARGIN`).
const ARC_XY_MARGIN: f64 = 0.025;
/// Z clearance margin for the holder against the stock (as `stock::Z_CLEAR_MARGIN`).
const ARC_Z_MARGIN: f64 = 0.015;
/// Most engagement samples one arc may take; a longer arc stays linear.
const MAX_SAMPLES_PER_ARC: usize = 20_000;
/// Most evidence-segment evaluations the guard may spend on one program; past it, every further
/// arc stays linear (proof unavailable within budget).
const MAX_GUARD_EVALS: u64 = 400_000_000;
/// Most chords an arc is linearised into.
const MAX_ARC_CHORDS: usize = 4096;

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
    /// How far (mm, in XY) the tool's real path may lie from this straight segment: 0 for a
    /// linear move the controller runs as written, the chord deviation for an arc's chord.
    slack: f64,
    lo: [f64; 2],
    hi: [f64; 2],
}

impl GuardSeg {
    fn new(a: [f64; 3], b: [f64; 3], tool: GuardTool) -> Self {
        Self::with_slack(a, b, tool, 0.0)
    }

    fn with_slack(a: [f64; 3], b: [f64; 3], tool: GuardTool, slack: f64) -> Self {
        let r = if tool.is_flat {
            tool.radius
        } else {
            ((-a[2]).max(-b[2]).max(0.0) * tool.tan_half).min(tool.radius)
        };
        Self {
            a,
            b,
            tool,
            slack: slack.max(0.0),
            lo: [a[0].min(b[0]) - r - 0.05, a[1].min(b[1]) - r - 0.05],
            hi: [a[0].max(b[0]) + r + 0.05, a[1].max(b[1]) + r + 0.05],
        }
    }

    /// Deepest Z (stock-relative `<= 0`) carved at `(x, y)` by this committed segment.
    #[cfg(test)]
    fn carved_z(&self, x: f64, y: f64) -> f64 {
        self.carved_z_within(x, y, 0.0)
    }

    /// A depth (stock-relative `<= 0`) that the real sweep behind this segment is guaranteed to
    /// have carved at EVERY point within `erode` mm of `(x, y)`. Never deeper than the true sweep:
    /// both `erode` and the segment's own `slack` shrink the tool (flat: radius `R - e`; cone: the
    /// surface raised by `e / tan(theta/2)`, reach `R - e`), with `e = erode + slack`.
    #[inline]
    fn carved_z_within(&self, x: f64, y: f64, erode: f64) -> f64 {
        let e = erode.max(0.0) + self.slack;
        if x < self.lo[0] || x > self.hi[0] || y < self.lo[1] || y > self.hi[1] {
            return 0.0;
        }
        let reach = self.tool.radius - e;
        if reach <= 0.0 {
            return 0.0;
        }
        let dx = self.b[0] - self.a[0];
        let dy = self.b[1] - self.a[1];
        let dz = self.b[2] - self.a[2];
        let l2 = dx * dx + dy * dy;
        // Unclamped projection onto the segment's line, and the perpendicular distance to it.
        let t_u = if l2 < 1e-12 {
            0.0
        } else {
            ((x - self.a[0]) * dx + (y - self.a[1]) * dy) / l2
        };
        let d_perp2 = (x - (self.a[0] + dx * t_u)).powi(2) + (y - (self.a[1] + dy * t_u)).powi(2);
        if self.tool.is_flat {
            if d_perp2 > reach * reach {
                return 0.0;
            }
            if l2 < 1e-12 {
                return self.a[2].min(self.b[2]).min(0.0);
            }
            // The tool covers (x, y) exactly for t in [t_u - h, t_u + h] (a chord of the disk of
            // radius `reach` around the point), intersected with the segment [0, 1].
            let h = ((reach * reach - d_perp2).max(0.0) / l2).sqrt();
            let t1 = (t_u - h).max(0.0);
            let t2 = (t_u + h).min(1.0);
            if t1 > t2 {
                return 0.0;
            }
            // Z is linear in t: the deepest covered point is an end of the interval.
            return (self.a[2] + dz * t1).min(self.a[2] + dz * t2).min(0.0);
        }
        // Sharp V-bit cone: z(t) + (dist(p, seg(t)) + e) / k is convex in t; its minimum on
        // [0, 1] is at the clamped stationary point. Points the cone does not reach (dist > reach,
        // or the surface above the stock) contribute nothing, which can only under-claim.
        let k = self.tool.tan_half;
        let eval = |t: f64| -> f64 {
            let z = self.a[2] + dz * t;
            let d = (x - (self.a[0] + dx * t)).hypot(y - (self.a[1] + dy * t));
            if d > reach {
                return 0.0;
            }
            (z + (d + e) / k).min(0.0)
        };
        let t_c = t_u.clamp(0.0, 1.0);
        let mut best = eval(0.0).min(eval(1.0)).min(eval(t_c));
        if dz.abs() > 1e-12 && l2 > 1e-12 {
            let s_sq = l2 / (k * k) - dz * dz;
            if s_sq > 1e-12 {
                let dt = -dz * d_perp2.sqrt() / (l2.sqrt() * s_sq.sqrt());
                best = best.min(eval((t_u + dt).clamp(0.0, 1.0)));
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
        Self {
            cell: cell.clamp(2.0, 16.0),
            segs: Vec::new(),
            buckets: HashMap::new(),
        }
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

    /// A depth every point within `erode` of `(x, y)` is guaranteed to be carved to by the
    /// committed sweeps; `evals` counts the segment evaluations spent. Segments the index dropped
    /// (too large or over its size cap) are simply missing, which can only under-claim.
    #[inline]
    fn carved_z_within(&self, x: f64, y: f64, erode: f64, evals: &mut u64) -> f64 {
        let key = (
            (x / self.cell).floor() as i32,
            (y / self.cell).floor() as i32,
        );
        let Some(ids) = self.buckets.get(&key) else {
            return 0.0;
        };
        *evals += ids.len() as u64;
        let mut best = 0.0_f64;
        for &id in ids {
            best = best.min(self.segs[id as usize].carved_z_within(x, y, erode));
        }
        best
    }
}

/// A circular arc linearised into chords, with a proven bound on how far the real arc lies from
/// them.
struct ArcChords {
    pts: Vec<[f64; 2]>,
    /// Upper bound (mm) on the XY distance from any point of the controller's arc to the chord
    /// polyline and back: the largest chord sagitta plus the radius mismatch between the rounded
    /// start and end (the controller blends it in; the chords interpolate it linearly).
    dev: f64,
}

/// Linearise a 2D circular arc into chords of sagitta `<= 0.005 mm` where the chord cap allows,
/// and return the actual deviation bound (which grows past 0.005 mm on very large arcs).
fn arc_chords(start: [f64; 2], end: [f64; 2], center: [f64; 2], cw: bool) -> Option<ArcChords> {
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
    let r_max = r0.max(r1);
    let max_step = if r_max > 0.005 {
        2.0 * (1.0 - 0.005 / r_max).clamp(-1.0, 1.0).acos()
    } else {
        0.5
    };
    let steps = (sweep.abs() / max_step.max(1e-6))
        .ceil()
        .clamp(2.0, MAX_ARC_CHORDS as f64) as usize;
    let mut pts = Vec::with_capacity(steps + 1);
    pts.push(start);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let ang = a0 + sweep * t;
        let r = r0 + (r1 - r0) * t;
        pts.push([center[0] + r * ang.cos(), center[1] + r * ang.sin()]);
    }
    pts.push(end);
    let half = 0.5 * sweep.abs() / steps as f64;
    let sagitta = r_max * (1.0 - half.cos());
    Some(ArcChords {
        pts,
        dev: sagitta + (r1 - r0).abs() + 1e-9,
    })
}

/// Concrete `ArcGuard` validating every post-fitted arc in V-carve operations against
/// continuous boundary clearance, swept-stock tip stepdown, and V-bit cone-flank stepdown.
pub(in crate::toolpath) struct VCarveArcGuard {
    ox: f64,
    oy: f64,
    zt: f64,
    ops: Vec<Option<VCarveOpArcCtx>>,
    indices: Vec<Option<OpSweepIndex>>,
    /// Evidence-segment evaluations spent so far (see `MAX_GUARD_EVALS`).
    evals: u64,
}

impl VCarveArcGuard {
    pub(in crate::toolpath) fn new(
        ox: f64,
        oy: f64,
        zt: f64,
        ops: Vec<Option<VCarveOpArcCtx>>,
    ) -> Self {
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
        Self {
            ox,
            oy,
            zt,
            ops,
            indices,
            evals: 0,
        }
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
    [
        std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ],
    [0.0, 1.0],
    [
        -std::f64::consts::FRAC_1_SQRT_2,
        std::f64::consts::FRAC_1_SQRT_2,
    ],
    [-1.0, 0.0],
    [
        -std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
    ],
    [0.0, -1.0],
    [
        std::f64::consts::FRAC_1_SQRT_2,
        -std::f64::consts::FRAC_1_SQRT_2,
    ],
];

impl ArcGuard for VCarveArcGuard {
    fn observe_linear(
        &mut self,
        op: Option<usize>,
        tool_id: &str,
        from_work: [f64; 3],
        to_work: [f64; 3],
    ) {
        let Some(op_idx) = op else { return };
        let Some(Some(ctx)) = self.ops.get(op_idx) else {
            return;
        };
        let Some(tool) = Self::resolve_tool(ctx, tool_id) else {
            return;
        };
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
        // Arcs outside V-carve operations are not this guard's to judge.
        let Some(op_idx) = cand.op else { return true };
        let Some(Some(ctx)) = self.ops.get(op_idx) else {
            return true;
        };
        // A tool of a V-carve operation whose sweep this guard cannot model (a rounded or
        // flat-tipped V-bit): no proof, so the arc stays linear.
        let Some(tool) = Self::resolve_tool(ctx, cand.tool_id) else {
            return false;
        };
        let obs = if tool.is_flat {
            match &ctx.flat_obstacles {
                Some(o) => o,
                None => return false,
            }
        } else {
            &ctx.obstacles
        };
        if !obs.clamps_ok || obs.holder_unknown || self.evals > MAX_GUARD_EVALS {
            return false;
        }
        // Planner frame (stock top at 0 unless air-cut lifted) and depth below the operation's top.
        let z_plan = cand.z_work_mm - self.zt;
        let z = z_plan - ctx.z0;
        let start = [
            cand.start_work_mm[0] + self.ox,
            cand.start_work_mm[1] + self.oy,
        ];
        let end = [cand.end_work_mm[0] + self.ox, cand.end_work_mm[1] + self.oy];
        let center = [
            cand.center_work_mm[0] + self.ox,
            cand.center_work_mm[1] + self.oy,
        ];
        let Some(ArcChords { pts, dev }) = arc_chords(start, end, center, cand.cw) else {
            return false;
        };
        let arc_len: f64 = pts
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
            .sum();
        if arc_len / ENGAGE_STEP + pts.len() as f64 > MAX_SAMPLES_PER_ARC as f64 {
            return false;
        }

        // 1. Machine travel (or, with unknown travel, the stock footprint): the chord vertices'
        //    hull contains the chords, and the arc lies within `dev` of them.
        if pts.iter().any(|p| {
            p[0] < dev - 0.01
                || p[1] < dev - 0.01
                || p[0] > obs.reach[0] - dev + 0.01
                || p[1] > obs.reach[1] - dev + 0.01
        }) {
            return false;
        }

        // 2. Clamps: cutter/shank body and holder, widened by `dev`.
        let holder = obs.holder.map(|h| Holder {
            r: h.r + dev,
            stick: h.stick,
        });
        for w in pts.windows(2) {
            let (a3, b3) = ([w[0][0], w[0][1], z_plan], [w[1][0], w[1][1], z_plan]);
            if obs
                .clamps
                .iter()
                .any(|c| checks::clamp_contact_seg(c, a3, b3, obs.body_r + dev, holder).is_some())
            {
                return false;
            }
        }
        if z >= -1e-9 {
            // Above the operation's top: no stock, walls or prior sweeps to check against.
            return true;
        }
        let d = -z;

        // 3. Holder against the real stock top (Z = 0).
        if let Some(h) = obs.holder {
            if (-z_plan) + ARC_Z_MARGIN >= h.stick {
                return false;
            }
        }

        // 4. On sharp-cone V-bit non-final roughing passes (`d < v_max_depth`), an arc bowing away
        //    from its linear chords by `sag` shifts the carved cone vertically by `sag / tan(theta/2)`,
        //    leaving extra axial stock for the deeper pass below. Final-depth passes have no deeper
        //    pass underneath and are verified against boundary clearance and engagement below.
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

        // 5. Walls: the cutter at this depth, and the shank where the depth exceeds the flute
        //    length, stay clear of the boundary along the real arc (chords widened by `dev`).
        let req_r = if tool.is_flat {
            tool.radius + d * tool.tan_half + tool.wall_stock
        } else {
            ctx.geo.r_at(d)
        };
        let shank_rubs = obs.flute > 0.0 && d > obs.flute + 1e-6;
        for w in pts.windows(2) {
            if !ctx
                .boundary
                .permits_cone(w[0], w[1], req_r + dev, req_r + dev)
            {
                return false;
            }
            if shank_rubs
                && !ctx
                    .boundary
                    .permits_flat(w[0], w[1], obs.shank_r + ARC_XY_MARGIN + dev)
            {
                return false;
            }
        }

        // 6. Prior-sweep tip and V-bit flank engagement, sampled every `ENGAGE_STEP` mm along the
        //    chords. Each sample asks for the depth guaranteed within `dev` of it, so the real
        //    tip position on the arc is covered.
        let Some(Some(idx)) = self.indices.get(op_idx) else {
            return false;
        };
        let mut evals = 0_u64;
        let step_tol = 0.008;
        let flank_tol = 0.012;
        let r_surf = if tool.is_flat {
            tool.radius
        } else {
            (d * tool.tan_half).min(tool.radius)
        };
        let mut ok = true;
        'arc: for w in pts.windows(2) {
            let seg_len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
            let sub = (seg_len / ENGAGE_STEP).ceil().max(1.0) as usize;
            for i in 0..=sub {
                let t = i as f64 / sub as f64;
                let x = w[0][0] + (w[1][0] - w[0][0]) * t;
                let y = w[0][1] + (w[1][1] - w[0][1]) * t;
                let prev_z = idx.carved_z_within(x, y, dev, &mut evals);
                let fresh = (prev_z - z).max(0.0);
                if fresh > tool.pass_depth + step_tol {
                    ok = false;
                    break 'arc;
                }
                if !tool.is_flat && d > tool.pass_depth + step_tol {
                    for frac in [0.5_f64, 0.85_f64] {
                        let rho = r_surf * frac;
                        let z_cone = z + rho / tool.tan_half;
                        if z_cone >= -tool.pass_depth - step_tol {
                            continue;
                        }
                        for [ca, sa] in FLANK_DIRS {
                            let prev_f =
                                idx.carved_z_within(x + rho * ca, y + rho * sa, dev, &mut evals);
                            if (prev_f - z_cone) > tool.pass_depth + flank_tol {
                                ok = false;
                                break 'arc;
                            }
                        }
                    }
                }
            }
        }
        self.evals += evals;
        if !ok || self.evals > MAX_GUARD_EVALS {
            return false;
        }

        // Accepted: commit the chords to the prior-sweep evidence in execution order, each with
        // the arc's deviation bound as slack so the evidence stays inside the real sweep.
        if let Some(Some(idx_mut)) = self.indices.get_mut(op_idx) {
            for w in pts.windows(2) {
                idx_mut.push(GuardSeg::with_slack(
                    [w[0][0], w[0][1], z],
                    [w[1][0], w[1][1], z],
                    tool,
                    dev,
                ));
            }
        }
        true
    }
}

/// Spacing (mm) of the engagement samples along an arc's chords.
const ENGAGE_STEP: f64 = 0.15;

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
                [
                    ((20.0 + r * a.cos()) * crate::toolpath::geom::S).round() as i64,
                    ((20.0 + r * a.sin()) * crate::toolpath::geom::S).round() as i64,
                ]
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
        let mut data = crate::shapes::blank_project().data;
        data.stock.w = 100.0;
        data.stock.h = 100.0;
        data.machine = None;
        VCarveOpArcCtx {
            boundary,
            geo,
            v_tool_id: "v60".into(),
            v_pass_depth: pass_depth,
            v_max_depth: max_depth,
            flat_tool: None,
            z0: 0.0,
            obstacles: ArcObstacles::new(
                &PlanEnv::of(&data, &crate::model::Machine::default()),
                &tool,
            ),
            flat_obstacles: None,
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
        assert!(
            !guard.accept_arc(&bad_sag),
            "excessive multi-pass sagitta must fall back to linear"
        );

        // 2. Safe Pass 1 arc (depth 0.9 <= pass_depth 1.0, inside circle, tight sagitta 0.003 mm) is accepted.
        let ok_pass1 = ArcCandidate {
            max_chord_sagitta_mm: 0.003,
            ..bad_sag
        };
        assert!(
            guard.accept_arc(&ok_pass1),
            "valid Pass 1 arc inside boundary must be accepted"
        );

        // 3. Pass 2 arc at z = -1.8 right on top of Pass 1's committed arc is accepted (fresh = 0.9 <= 1.0).
        let ok_pass2 = ArcCandidate {
            z_work_mm: -1.8,
            ..ok_pass1
        };
        assert!(
            guard.accept_arc(&ok_pass2),
            "Pass 2 arc backed by Pass 1 committed sweep must be accepted"
        );

        // 4. Pass 2 arc on the OPPOSITE quadrant (no prior Pass 1 sweep -> fresh = 1.8 > 1.0) is rejected.
        let unbacked_pass2 = ArcCandidate {
            start_work_mm: [20.0 - r, 20.0],
            end_work_mm: [20.0, 20.0 - r],
            z_work_mm: -1.8,
            ..ok_pass1
        };
        assert!(
            !guard.accept_arc(&unbacked_pass2),
            "deep arc without prior swept stock must be rejected"
        );

        // 5. Arc bowing outside the circle boundary (r = 9.8, cone radius at d=0.9 is ~0.52 > 0.2 clearance) is rejected.
        let outside = ArcCandidate {
            start_work_mm: [29.8, 20.0],
            end_work_mm: [20.0, 29.8],
            z_work_mm: -0.9,
            ..ok_pass1
        };
        assert!(
            !guard.accept_arc(&outside),
            "arc violating cone-to-wall clearance must be rejected"
        );
    }

    fn flat_tool(radius: f64) -> GuardTool {
        GuardTool {
            is_flat: true,
            radius,
            tan_half: 0.5,
            pass_depth: 1.0,
            wall_stock: 0.0,
        }
    }

    /// Analytic reference: deepest Z the swept tool reaches at `(x, y)`, by brute force over a
    /// fine parameter grid of the straight segment (flat bottom of radius `r`, or a sharp cone).
    fn brute_carved(a: [f64; 3], b: [f64; 3], tool: GuardTool, x: f64, y: f64) -> f64 {
        let mut best = 0.0_f64;
        let n = 10_000;
        for i in 0..=n {
            let t = i as f64 / n as f64;
            let c = [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ];
            let d = (x - c[0]).hypot(y - c[1]);
            if d > tool.radius {
                continue;
            }
            let z = if tool.is_flat {
                c[2]
            } else {
                c[2] + d / tool.tan_half
            };
            best = best.min(z);
        }
        best
    }

    /// Distance from `(x, y)` to the segment's XY projection.
    fn seg_dist(a: [f64; 3], b: [f64; 3], x: f64, y: f64) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - a[0] - dx * t).hypot(y - a[1] - dy * t)
    }

    /// Flat-tool sweeps over a sloping segment: the contact interval comes from the unclamped
    /// projection, so points beyond either end never claim depth from outside the interval.
    #[test]
    fn flat_carved_z_matches_analytic_reference_on_sloping_segments_and_endpoints() {
        let tool = flat_tool(1.5);
        let rising = GuardSeg::new([0.0, 0.0, -3.0], [10.0, 0.0, -1.0], tool);
        // Beyond the shallow end, off-axis: true interval [0.938, 1] -> z = -1.1236 (old code: -1.2).
        let z = rising.carved_z(10.5, 1.0);
        let exact = -3.0 + 2.0 * (1.05 - (1.25_f64 / 100.0).sqrt());
        assert!(
            (z - exact).abs() < 1e-9,
            "beyond shallow end: {z} vs {exact}"
        );
        assert!(
            z >= brute_carved(rising.a, rising.b, tool, 10.5, 1.0) - 3e-3,
            "never deeper than the true sweep"
        );
        // On the axis beyond the end: interval [0.95, 1] -> -1.1 (old code: -1.2236).
        assert!((rising.carved_z(11.0, 0.0) - -1.1).abs() < 1e-9);
        // Exactly at reach: touches only the endpoint.
        assert!((rising.carved_z(11.5, 0.0) - -1.0).abs() < 1e-9);
        assert_eq!(rising.carved_z(11.6, 0.0), 0.0);
        // Before the deep start: the deep end is reached.
        assert!((rising.carved_z(-1.0, 0.0) - -3.0).abs() < 1e-9);

        let falling = GuardSeg::new([0.0, 0.0, -1.0], [10.0, 0.0, -3.0], tool);
        let z = falling.carved_z(-0.5, 1.0);
        let exact = -1.0 - 2.0 * (-0.05 + (1.25_f64 / 100.0).sqrt());
        assert!(
            (z - exact).abs() < 1e-9,
            "before shallow start: {z} vs {exact}"
        );

        // Grid sweep against the brute-force reference (its own discretisation error is below
        // 3e-3 mm): never deeper, and never shallower beyond that.
        for seg in [
            rising,
            falling,
            GuardSeg::new([2.0, 1.0, -0.4], [4.0, 6.0, -2.4], tool),
        ] {
            for ix in -8..=48 {
                for iy in -8..=8 {
                    let (x, y) = (
                        ix as f64 * 0.25,
                        iy as f64 * 0.25 + if seg.a[1] == 1.0 { 3.0 } else { 0.0 },
                    );
                    // an exact tangency (measure zero) may round either way
                    if (seg_dist(seg.a, seg.b, x, y) - tool.radius).abs() < 1e-4 {
                        continue;
                    }
                    let got = seg.carved_z(x, y);
                    let want = brute_carved(seg.a, seg.b, tool, x, y);
                    assert!(
                        got >= want - 3e-3,
                        "claims more than swept at ({x},{y}): {got} < {want}"
                    );
                    assert!(
                        got <= want + 3e-3,
                        "loses depth at ({x},{y}): {got} vs {want}"
                    );
                }
            }
        }
    }

    /// The sharp-cone branch is exact against the same reference on sloping segments.
    #[test]
    fn cone_carved_z_matches_analytic_reference_on_sloping_segments() {
        let tool = GuardTool {
            is_flat: false,
            radius: 6.0,
            tan_half: (30.0_f64).to_radians().tan(),
            pass_depth: 1.0,
            wall_stock: 0.0,
        };
        for seg in [
            GuardSeg::new([0.0, 0.0, -3.0], [10.0, 0.0, -1.0], tool),
            GuardSeg::new([0.0, 0.0, -0.2], [3.0, 4.0, -2.5], tool),
        ] {
            for ix in -8..=52 {
                for iy in -8..=24 {
                    let (x, y) = (ix as f64 * 0.25, iy as f64 * 0.25);
                    let got = seg.carved_z(x, y);
                    let want = brute_carved(seg.a, seg.b, tool, x, y);
                    assert!(
                        got >= want - 3e-3,
                        "claims more than swept at ({x},{y}): {got} < {want}"
                    );
                    assert!(
                        got <= want + 3e-3,
                        "loses depth at ({x},{y}): {got} vs {want}"
                    );
                }
            }
        }
    }

    /// `ArcChords::dev` bounds the distance from the true arc to its chords, also when the chord
    /// cap makes the sagitta far larger than 0.005 mm, and when the rounded radii differ.
    #[test]
    fn arc_chords_deviation_bounds_the_true_arc() {
        for (r0, r1, sweep_frac, cw) in [
            (5.0, 5.0, 0.25, false),
            (50_000.0, 50_000.0, 0.999, true),
            (10.0, 10.004, 0.5, false),
        ] {
            let c = [0.0, 0.0];
            let a1 = std::f64::consts::TAU * sweep_frac * if cw { -1.0 } else { 1.0 };
            let start = [r0, 0.0];
            let end = [r1 * a1.cos(), r1 * a1.sin()];
            let ch = arc_chords(start, end, c, cw).unwrap();
            assert!(ch.pts.len() <= MAX_ARC_CHORDS + 1);
            let poly_dist = |p: [f64; 2]| {
                ch.pts
                    .windows(2)
                    .map(|w| {
                        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
                        let t = (((p[0] - w[0][0]) * dx + (p[1] - w[0][1]) * dy)
                            / (dx * dx + dy * dy))
                            .clamp(0.0, 1.0);
                        (p[0] - w[0][0] - dx * t).hypot(p[1] - w[0][1] - dy * t)
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            // The controller's arc: radius r0 from the start (it absorbs the end mismatch).
            for i in 0..=2000 {
                let a = a1 * i as f64 / 2000.0;
                let p = [r0 * a.cos(), r0 * a.sin()];
                assert!(
                    poly_dist(p) <= ch.dev,
                    "r={r0}: {} > dev {}",
                    poly_dist(p),
                    ch.dev
                );
            }
            if r0 > 1000.0 {
                assert!(
                    ch.dev > 0.005,
                    "the chord cap must show up in the bound, got {}",
                    ch.dev
                );
            }
        }
    }

    /// Issue 3: an accepted arc's committed evidence never claims removal outside the real sweep.
    /// A flat-bottom sweep along an r = 5 arc with tool radius 1.5 removes the annulus 3.5..6.5;
    /// points just inside 3.5 must stay uncut in the evidence (inscribed chords at full radius
    /// would reach `3.5 - sagitta`).
    #[test]
    fn accepted_arc_evidence_stays_inside_the_true_sweep() {
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.flat_tool = Some(("f3".into(), 1.5, 1.0, 0.0));
        let mut data = crate::shapes::blank_project().data;
        data.stock.w = 100.0;
        data.stock.h = 100.0;
        data.machine = None;
        let flat = Tool {
            id: "f3".into(),
            name: "3 mm flat".into(),
            sys: "mm".into(),
            shape: "flat".into(),
            angle: 0.0,
            flutes: 2,
            dia: 3.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 1.0,
            notes: String::new(),
            tip: 0.0,
            arc: 0.0,
            concave: false,
            flute: 10.0,
            shank: 3.0,
            stick: 25.0,
            color: None,
            number: None,
            length_offset: None,
        };
        ctx.flat_obstacles = Some(ArcObstacles::new(
            &PlanEnv::of(&data, &crate::model::Machine::default()),
            &flat,
        ));
        // Shallow flat pass, big circle boundary: the arc is accepted.
        let mut guard = VCarveArcGuard::new(0.0, 0.0, 0.0, vec![Some(ctx)]);
        let c = [20.0, 20.0];
        let arc = ArcCandidate {
            op: Some(0),
            tool_id: "f3",
            start_work_mm: [25.0, 20.0],
            end_work_mm: [20.0, 25.0],
            center_work_mm: c,
            z_work_mm: -0.5,
            cw: false,
            max_chord_sagitta_mm: 0.003,
        };
        // Clear the way: a prior pass at the same depth so engagement passes.
        assert!(
            guard.accept_arc(&arc),
            "safe shallow flat arc must be accepted"
        );
        let idx = guard.indices[0].as_ref().unwrap();
        let mut evals = 0;
        for i in 1..90 {
            let a = (i as f64).to_radians();
            for rho in [3.5 - 1e-4, 6.5 + 1e-4] {
                let (x, y) = (c[0] + rho * a.cos(), c[1] + rho * a.sin());
                assert_eq!(
                    idx.carved_z_within(x, y, 0.0, &mut evals),
                    0.0,
                    "claims removal outside the sweep at rho {rho}"
                );
            }
            // ... while well inside the annulus it does claim the floor.
            let (x, y) = (c[0] + 5.0 * a.cos(), c[1] + 5.0 * a.sin());
            assert!((idx.carved_z_within(x, y, 0.0, &mut evals) - -0.5).abs() < 1e-9);
        }
    }

    /// Issue 4: arcs are revalidated against clamps, holder stick-out, machine travel (or the
    /// stock with unknown travel), the shank below the flute, unmodelled tools and the budget.
    #[test]
    fn arc_guard_rejects_clamp_holder_travel_shank_unmodelled_tool_and_budget() {
        let base = ArcCandidate {
            op: Some(0),
            tool_id: "v60",
            start_work_mm: [25.0, 20.0],
            end_work_mm: [20.0, 25.0],
            center_work_mm: [20.0, 20.0],
            z_work_mm: -0.5,
            cw: false,
            max_chord_sagitta_mm: 0.003,
        };
        let accept = |ctx: VCarveOpArcCtx, cand: &ArcCandidate<'_>| {
            VCarveArcGuard::new(0.0, 0.0, 0.0, vec![Some(ctx)]).accept_arc(cand)
        };
        assert!(
            accept(test_circle_ctx(1.0, 1.0), &base),
            "control: the plain arc is accepted"
        );

        // Clamp 2 mm outside the arc's bulge, within the 6 mm shank body radius.
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.obstacles.clamps.push(Clamp {
            x: 25.6,
            y: 24.0,
            w: 5.0,
            h: 5.0,
            height: 10.0,
        });
        assert!(
            !accept(ctx, &base),
            "clamp within the body radius of the arc"
        );

        // Holder known with 0.4 mm stick-out: the 0.5 mm deep arc puts the holder in the stock.
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.obstacles.holder = Some(Holder {
            r: 15.0,
            stick: 0.4,
        });
        assert!(!accept(ctx, &base), "insufficient stick-out");
        // Holder check on but its data missing: no proof.
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.obstacles.holder_unknown = true;
        assert!(!accept(ctx, &base), "unknown holder data");

        // Unknown machine travel: the stock (100 x 100) bounds it; an arc reaching past it fails.
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.obstacles.reach = [24.0, 100.0];
        assert!(!accept(ctx, &base), "arc beyond the reachable region");

        // Short flute (0.3 mm), 6 mm shank, 10 mm radius circle, 0.5 mm deep: an arc at r = 7.5
        // keeps 2.5 mm to the wall, enough for the cone (0.29 mm) but not for the shank (3 mm).
        let mut ctx = test_circle_ctx(1.0, 1.0);
        ctx.obstacles.flute = 0.3;
        let near_wall = ArcCandidate {
            start_work_mm: [27.5, 20.0],
            end_work_mm: [20.0, 27.5],
            ..base
        };
        assert!(
            accept(test_circle_ctx(1.0, 1.0), &near_wall),
            "control: cone at 0.5 mm clears the wall"
        );
        assert!(
            !accept(ctx, &near_wall),
            "shank below the flute rubs the wall"
        );

        // A tool of the operation the guard cannot model (not the sharp V-bit or the flat mill).
        assert!(!accept(
            test_circle_ctx(1.0, 1.0),
            &ArcCandidate {
                tool_id: "ballnose",
                ..base
            }
        ));

        // Work budget already spent: no proof within budget.
        let mut g = VCarveArcGuard::new(0.0, 0.0, 0.0, vec![Some(test_circle_ctx(1.0, 1.0))]);
        g.evals = MAX_GUARD_EVALS + 1;
        assert!(!g.accept_arc(&base), "over budget");
    }
}
