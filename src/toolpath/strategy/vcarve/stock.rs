//! Conservative operation-local swept-stock evidence, obstacle/shank/holder checks,
//! traversed medial-edge linking, and machine-time transition selection (Phase 4).
//!
//! Safety invariants:
//! - Stock evidence records ONLY actually committed cutting moves in execution order
//!   (never predicted future moves and never rapid moves).
//! - Clearance proofs use a strict inner approximation (triangle-inequality covering grid
//!   plus monotonic top-of-slice radius against bottom-of-slice cleared depth) with
//!   conservative XY (`0.025 mm`) and Z (`0.015 mm`) margins covering radial, chord, and
//!   metric/imperial post rounding tolerances.
//! - Novel low links and partial retracts are ALWAYS feed moves (`G1`, never low-Z `G0`
//!   rapids) and require full obstacle (clamps, holder, shank, machine bounds) and
//!   boundary/island clearance proofs.
//! - Redundant-roughing omission applies ONLY to `VRough` and upper `FloorInterior` roughing
//!   passes; required final engraving (`VFinish`) is never omitted.

use super::medial::{Boundary, CutPath};
use super::route::{cut_feed, MotionCost, PathRole, SegmentKind, StageTask, VPath};
use crate::checks::{self, Holder};
use crate::model::{Clamp, Machine, ProjectData, Tool};
use crate::toolpath::oppath::{Cancel, GenError, Item, MoveKind};
use crate::toolpath::ToolGeo;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// Conservative XY margin (mm) covering 0.006 mm radial margin, 0.015 mm chord error,
/// imperial post rounding (0.00254 mm), and floating-point slack.
pub(super) const XY_CLEAR_MARGIN: f64 = 0.025;
/// Conservative Z margin (mm) covering vertical rounding and numerical slack.
pub(super) const Z_CLEAR_MARGIN: f64 = 0.015;
/// Hard cap on stored committed sweeps (conservative stop-recording beyond cap).
const MAX_SWEEPS: usize = 200_000;
/// Hard cap on spatial-grid bucket entries.
const MAX_BUCKET_ENTRIES: usize = 1_000_000;
/// Hard cap on Dijkstra node pops when searching previously traversed medial edges.
const MAX_GRAPH_LINK_POPS: usize = 512;
/// Hard cap on traversed graph edges to keep memory bounded.
const MAX_TRAVERSED_EDGES: usize = 100_000;
/// Maximum allowed XY length (mm) of a single medial-edge backtrack search.
const MAX_BACKTRACK_LEN_MM: f64 = 50.0;
/// Hard cap on spatial cells inspected in one segment clearance query (O(1) worst-case bound).
const MAX_QUERY_CELLS: usize = 64;
/// Hard cap on unique candidate sweeps evaluated per clearance query.
const MAX_QUERY_CANDS: usize = 256;
/// Minimum safe-Z clearance above stock top to consider an above-stock partial retract feed link.
const ABOVE_STOCK_PARTIAL_Z_CLEAR: f64 = 1.0;

#[inline]
fn dist2_xy(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

/// Checks fixture clamps, tool holder, shank/flute body radius, and machine travel limits
/// for candidate low links and partial retracts.
pub(super) struct ObstacleChecker<'a> {
    clamps: &'a [Clamp],
    holder: Option<Holder>,
    body_r: f64,
    flute: f64,
    shank_r: f64,
    machine_x: f64,
    machine_y: f64,
    z0: f64,
    sz: f64,
    /// True only when machine travel dimensions and enabled holder parameters are valid and finite.
    pub(super) obstacles_known: bool,
}

impl<'a> ObstacleChecker<'a> {
    pub(super) fn new(
        data: &'a ProjectData,
        machine: &'a Machine,
        tool: &Tool,
        z0: f64,
        sz: f64,
    ) -> Self {
        let holder = if machine.holder_on {
            match machine.holder {
                Some(dia) if dia.is_finite() && dia > 0.0 && tool.stick.is_finite() && tool.stick > 0.0 => {
                    Some(Holder { r: dia * 0.5 + XY_CLEAR_MARGIN, stick: tool.stick })
                }
                _ => None,
            }
        } else {
            None
        };
        let holder_ok = !machine.holder_on || holder.is_some();
        let dims_ok = machine.x.is_finite()
            && machine.y.is_finite()
            && machine.z.is_finite()
            && machine.x > 0.0
            && machine.y > 0.0
            && machine.z > 0.0
            && z0.is_finite()
            && sz.is_finite();
        let clamps_ok = data.clamps.iter().all(|c| {
            c.x.is_finite()
                && c.y.is_finite()
                && c.w.is_finite()
                && c.h.is_finite()
                && c.height.is_finite()
                && c.w >= 0.0
                && c.h >= 0.0
                && c.height >= 0.0
        });
        let shank_r = (tool.shank * 0.5).max(tool.dia * 0.5).max(0.0);
        let body_r = shank_r + XY_CLEAR_MARGIN;
        let flute = if tool.flute.is_finite() && tool.flute > 0.0 {
            tool.flute
        } else {
            0.0
        };
        Self {
            clamps: &data.clamps,
            holder,
            body_r,
            flute,
            shank_r,
            machine_x: machine.x,
            machine_y: machine.y,
            z0,
            sz,
            obstacles_known: holder_ok && dims_ok && clamps_ok,
        }
    }

    /// True if the straight 3D move `a -> b` stays clear of all configured clamps (cutter + holder).
    pub(super) fn seg_clear_of_clamps(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        if self.clamps.is_empty() {
            return true;
        }
        // If holder checking is enabled but holder dimensions are missing, refuse low moves near clamps.
        if !self.obstacles_known {
            return false;
        }
        self.clamps
            .iter()
            .all(|c| checks::clamp_contact_seg(c, a, b, self.body_r, self.holder).is_none())
    }

    /// True if the straight 3D move `a -> b` is safe with respect to machine travel bounds,
    /// clamps, and tool holder (requires known obstacle and machine parameters).
    pub(super) fn seg_clear_of_obstacles(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        if !self.obstacles_known {
            return false;
        }
        for p in [a, b] {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return false;
            }
            if p[0] < -0.01 || p[1] < -0.01 || p[0] > self.machine_x + 0.01 || p[1] > self.machine_y + 0.01 {
                return false;
            }
        }
        self.seg_clear_of_clamps(a, b)
    }

    /// Conservative horizontal radius of the cutter (including shank above `flute` or `z_full`)
    /// at height slice `slice_h >= 0` (depth below `z0`) when the tip is at `tip_depth >= slice_h`.
    #[inline]
    pub(super) fn cutter_radius_at(&self, geo: &ToolGeo, tip_depth: f64, slice_h: f64) -> f64 {
        let dz = (tip_depth - slice_h).max(0.0);
        let mut r = geo.r_at(dz);
        if (self.flute > 0.0 && dz > self.flute) || dz > geo.z_full + 1e-9 {
            r = r.max(self.shank_r);
        }
        r
    }

    /// True when the tool tip at `tip_depth` does not plunge its non-cutting shank into solid walls
    /// along the segment `(a_xy -> b_xy)` beyond what `boundary` permits.
    pub(super) fn boundary_permits_with_shank(
        &self,
        boundary: &Boundary,
        geo: &ToolGeo,
        a_xy: [f64; 2],
        da: f64,
        b_xy: [f64; 2],
        db: f64,
    ) -> bool {
        let ra = self.cutter_radius_at(geo, da, 0.0) + XY_CLEAR_MARGIN;
        let rb = self.cutter_radius_at(geo, db, 0.0) + XY_CLEAR_MARGIN;
        let mid = [0.5 * (a_xy[0] + b_xy[0]), 0.5 * (a_xy[1] + b_xy[1])];
        boundary.contains(a_xy)
            && boundary.contains(b_xy)
            && boundary.contains(mid)
            && boundary.permits_cone(a_xy, b_xy, ra, rb)
    }

    /// Candidate above-stock partial-retract Z height (`> z0` and `< sz`), or `None` when
    /// safe Z is already too close to stock top or obstacles are unknown.
    pub(super) fn above_stock_partial_z(&self) -> Option<f64> {
        if !self.obstacles_known {
            return None;
        }
        let z_part = self.z0 + ABOVE_STOCK_PARTIAL_Z_CLEAR;
        if self.sz >= z_part + 1.0 {
            Some(z_part)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum SweepTool {
    Flat { radius: f64 },
    SharpCone { tan_half: f64, max_radius: f64 },
}

/// One actually-committed cutting segment in stock-relative positive depth coordinates (`a[2], b[2] >= 0`).
#[derive(Clone, Copy, Debug)]
struct CommittedSweep {
    a: [f64; 3],
    b: [f64; 3],
    tool: SweepTool,
}

impl CommittedSweep {
    #[inline]
    fn max_radius(&self) -> f64 {
        match self.tool {
            SweepTool::Flat { radius } => radius,
            SweepTool::SharpCone { tan_half, max_radius } => {
                (self.a[2].max(self.b[2]) * tan_half).min(max_radius)
            }
        }
    }

    /// Conservative sufficient check: returns true if a single cross-section along this committed
    /// sweep strictly contains the disk `B(center, need_r)` at depth `need_h` (margins already
    /// folded into `need_r` and `need_h`).
    #[inline]
    fn covers_disk_at(&self, center: [f64; 2], need_r: f64, need_h: f64) -> bool {
        let da = self.a[2];
        let db = self.b[2];
        if da.max(db) < need_h {
            return false;
        }
        match self.tool {
            SweepTool::Flat { radius } => {
                if radius < need_r {
                    return false;
                }
                let slack = radius - need_r;
                let slack2 = slack * slack;
                // Clip segment to the parameter interval [t0, t1] where depth(t) >= need_h.
                let (t0, t1) = if da >= need_h && db >= need_h {
                    (0.0, 1.0)
                } else {
                    let denom = db - da;
                    if denom.abs() <= 1e-12 {
                        return false;
                    }
                    let tc = ((need_h - da) / denom).clamp(0.0, 1.0);
                    if da >= need_h { (0.0, tc) } else { (tc, 1.0) }
                };
                let ax = self.a[0] + (self.b[0] - self.a[0]) * t0;
                let ay = self.a[1] + (self.b[1] - self.a[1]) * t0;
                let bx = self.a[0] + (self.b[0] - self.a[0]) * t1;
                let by = self.a[1] + (self.b[1] - self.a[1]) * t1;
                let (dx, dy) = (bx - ax, by - ay);
                let l2 = dx * dx + dy * dy;
                let d2 = if l2 <= 1e-12 {
                    dist2_xy(center, [ax, ay])
                } else {
                    let u = (((center[0] - ax) * dx + (center[1] - ay) * dy) / l2).clamp(0.0, 1.0);
                    dist2_xy(center, [ax + dx * u, ay + dy * u])
                };
                d2 <= slack2
            }
            SweepTool::SharpCone { tan_half, max_radius } => {
                let (dx, dy) = (self.b[0] - self.a[0], self.b[1] - self.a[1]);
                let l2 = dx * dx + dy * dy;
                let t_proj = if l2 <= 1e-12 {
                    0.0
                } else {
                    (((center[0] - self.a[0]) * dx + (center[1] - self.a[1]) * dy) / l2).clamp(0.0, 1.0)
                };
                // Check projection point and both endpoints; any single witness t in [0, 1]
                // with dist(center, seg(t)) + need_r <= r_cone(d(t) - need_h) is a valid proof.
                for t in [t_proj, 0.0, 1.0] {
                    let d = da + (db - da) * t;
                    if d <= need_h {
                        continue;
                    }
                    let r_avail = ((d - need_h) * tan_half).min(max_radius);
                    if r_avail < need_r {
                        continue;
                    }
                    let slack = r_avail - need_r;
                    let q = [self.a[0] + dx * t, self.a[1] + dy * t];
                    if dist2_xy(center, q) <= slack * slack {
                        return true;
                    }
                }
                false
            }
        }
    }
}

/// Checkpoint for zero-clone speculative stock rollback during candidate schedule scoring.
#[derive(Clone, Copy, Debug)]
pub(super) struct StockCheckpoint {
    sweep_len: usize,
    log_len: usize,
    bucket_entries: usize,
    max_sweep_r: f64,
    min_flat_r: f64,
    max_flat_depth: f64,
    max_depth: f64,
    has_flat_sweeps: bool,
    overflowed: bool,
    traversed_edges: usize,
    traversed_nodes: usize,
    traversed_node_depth_log: usize,
    traversed_edge_depth_log: usize,
}

/// Operation-local conservative record of completed cutter sweeps, spatially indexed for fast
/// inner-approximation clearance queries.
pub(super) struct StockEvidence {
    cell: f64,
    sweeps: Vec<CommittedSweep>,
    buckets: HashMap<(i32, i32), Vec<u32>>,
    bucket_entries: usize,
    /// Rollback log of bucket keys touched when `recording_rollback` is active.
    rollback_log: Vec<(i32, i32)>,
    recording_rollback: bool,
    max_sweep_r: f64,
    min_flat_r: f64,
    max_flat_depth: f64,
    max_depth: f64,
    has_flat_sweeps: bool,
    overflowed: bool,
    /// Committed flat-mill layer depths (positive, sorted ascending) for partial-retract probes.
    flat_depths: Vec<f64>,
    /// Already-committed V-bit medial/cut edges for safe backtrack links.
    traversed: TraversedGraph,
}

impl StockEvidence {
    #[cfg(test)]
    pub(super) fn new() -> Self {
        Self::with_cell(4.0)
    }

    pub(super) fn with_cell(cell: f64) -> Self {
        Self {
            cell: cell.clamp(4.0, 32.0),
            sweeps: Vec::new(),
            buckets: HashMap::new(),
            bucket_entries: 0,
            rollback_log: Vec::new(),
            recording_rollback: false,
            max_sweep_r: 0.0,
            min_flat_r: f64::INFINITY,
            max_flat_depth: 0.0,
            max_depth: 0.0,
            has_flat_sweeps: false,
            overflowed: false,
            flat_depths: Vec::new(),
            traversed: TraversedGraph::new(),
        }
    }

    #[inline]
    pub(super) fn has_sweeps(&self) -> bool {
        !self.sweeps.is_empty()
    }

    #[inline]
    pub(super) fn flat_depths(&self) -> &[f64] {
        &self.flat_depths
    }

    /// Begin a speculative transaction that can be rolled back without cloning the grid.
    pub(super) fn checkpoint(&mut self) -> StockCheckpoint {
        self.recording_rollback = true;
        StockCheckpoint {
            sweep_len: self.sweeps.len(),
            log_len: self.rollback_log.len(),
            bucket_entries: self.bucket_entries,
            max_sweep_r: self.max_sweep_r,
            min_flat_r: self.min_flat_r,
            max_flat_depth: self.max_flat_depth,
            max_depth: self.max_depth,
            has_flat_sweeps: self.has_flat_sweeps,
            overflowed: self.overflowed,
            traversed_edges: self.traversed.edge_count(),
            traversed_nodes: self.traversed.node_count(),
            traversed_node_depth_log: self.traversed.node_depth_log.len(),
            traversed_edge_depth_log: self.traversed.edge_depth_log.len(),
        }
    }

    /// Undo every sweep and traversed edge recorded after `cp`.
    pub(super) fn rollback(&mut self, cp: StockCheckpoint) {
        self.sweeps.truncate(cp.sweep_len);
        while self.rollback_log.len() > cp.log_len {
            let key = self.rollback_log.pop().unwrap();
            if let Some(vec) = self.buckets.get_mut(&key) {
                vec.pop();
            }
        }
        if self.rollback_log.is_empty() {
            self.recording_rollback = false;
        }
        self.bucket_entries = cp.bucket_entries;
        self.max_sweep_r = cp.max_sweep_r;
        self.min_flat_r = cp.min_flat_r;
        self.max_flat_depth = cp.max_flat_depth;
        self.max_depth = cp.max_depth;
        self.has_flat_sweeps = cp.has_flat_sweeps;
        self.overflowed = cp.overflowed;
        self.traversed.rollback(
            cp.traversed_nodes,
            cp.traversed_edges,
            cp.traversed_node_depth_log,
            cp.traversed_edge_depth_log,
        );
    }

    fn push_sweep(&mut self, sweep: CommittedSweep) {
        if self.overflowed || self.sweeps.len() >= MAX_SWEEPS {
            self.overflowed = true;
            return;
        }
        let r = sweep.max_radius();
        if !(r.is_finite() && r > 0.0) {
            return;
        }
        let id = self.sweeps.len() as u32;
        let x0 = sweep.a[0].min(sweep.b[0]) - r;
        let x1 = sweep.a[0].max(sweep.b[0]) + r;
        let y0 = sweep.a[1].min(sweep.b[1]) - r;
        let y1 = sweep.a[1].max(sweep.b[1]) + r;
        let ix0 = (x0 / self.cell).floor() as i32;
        let ix1 = (x1 / self.cell).floor() as i32;
        let iy0 = (y0 / self.cell).floor() as i32;
        let iy1 = (y1 / self.cell).floor() as i32;
        let count = ((ix1 as i64 - ix0 as i64 + 1).max(0) * (iy1 as i64 - iy0 as i64 + 1).max(0)) as usize;
        if self.bucket_entries.saturating_add(count) > MAX_BUCKET_ENTRIES {
            self.overflowed = true;
            return;
        }
        self.sweeps.push(sweep);
        self.max_sweep_r = self.max_sweep_r.max(r);
        let dmax = sweep.a[2].max(sweep.b[2]);
        self.max_depth = self.max_depth.max(dmax);
        if let SweepTool::Flat { radius } = sweep.tool {
            self.has_flat_sweeps = true;
            self.min_flat_r = self.min_flat_r.min(radius);
            self.max_flat_depth = self.max_flat_depth.max(dmax);
        }
        for ix in ix0..=ix1 {
            for iy in iy0..=iy1 {
                self.buckets.entry((ix, iy)).or_default().push(id);
                if self.recording_rollback {
                    self.rollback_log.push((ix, iy));
                }
            }
        }
        self.bucket_entries += count;
    }

    /// Record ONLY the actually emitted flat-end-mill cutting moves from `items` starting at `start`.
    pub(super) fn record_committed_flat_moves(
        &mut self,
        items: &[Item],
        start: [f64; 3],
        z0: f64,
        radius: f64,
    ) {
        if !(radius.is_finite() && radius > 0.0) {
            return;
        }
        let mut cur = start;
        for item in items {
            let Item::Move(seg) = item else { continue };
            let to = [
                seg.x().unwrap_or(cur[0]),
                seg.y().unwrap_or(cur[1]),
                seg.z().unwrap_or(cur[2]),
            ];
            if !seg.rapid {
                let da = (z0 - cur[2]).max(0.0);
                let db = (z0 - to[2]).max(0.0);
                if da > 1e-6 || db > 1e-6 {
                    self.push_sweep(CommittedSweep {
                        a: [cur[0], cur[1], da],
                        b: [to[0], to[1], db],
                        tool: SweepTool::Flat { radius },
                    });
                    if (da - db).abs() <= 1e-4
                        && da > 1e-3
                        && dist2_xy([cur[0], cur[1]], [to[0], to[1]]) > 1e-4
                        && !self.flat_depths.iter().any(|&d| (d - da).abs() < 1e-3)
                    {
                        self.flat_depths.push(da);
                    }
                }
            }
            cur = to;
        }
        self.flat_depths.sort_by(|a, b| a.total_cmp(b));
    }

    /// Record one actually-committed V-bit cutting segment (`a -> b` in stock coordinates).
    /// Nonlinear tools are skipped conservatively so no linear-cone assumption is ever made.
    pub(super) fn record_v_move(&mut self, a: [f64; 3], b: [f64; 3], z0: f64, geo: &ToolGeo) {
        if !(geo.cone && geo.rt == 0.0) {
            return;
        }
        let da = (z0 - a[2]).max(0.0);
        let db = (z0 - b[2]).max(0.0);
        if da <= 1e-6 && db <= 1e-6 {
            return;
        }
        self.push_sweep(CommittedSweep {
            a: [a[0], a[1], da],
            b: [b[0], b[1], db],
            tool: SweepTool::SharpCone { tan_half: geo.tn, max_radius: geo.r },
        });
        if dist2_xy([a[0], a[1]], [b[0], b[1]]) > 1e-6 && da > 1e-6 && db > 1e-6 {
            self.traversed.add_edge([a[0], a[1]], da, [b[0], b[1]], db, self.recording_rollback);
        }
    }

    /// Gather unique sweep IDs whose spatial buckets overlap the AABB `[lo, hi]`,
    /// filtered to sweeps reaching at least `min_depth`. Returns `false` if the query
    /// exceeds the O(1) cell/candidate budget (conservative refusal).
    fn query_aabb_candidates(
        &self,
        lo: [f64; 2],
        hi: [f64; 2],
        min_depth: f64,
        out: &mut Vec<u32>,
    ) -> bool {
        out.clear();
        if self.sweeps.is_empty() || self.max_depth < min_depth {
            return false;
        }
        let ix0 = (lo[0] / self.cell).floor() as i32;
        let ix1 = (hi[0] / self.cell).floor() as i32;
        let iy0 = (lo[1] / self.cell).floor() as i32;
        let iy1 = (hi[1] / self.cell).floor() as i32;
        let n_cells = ((ix1 as i64 - ix0 as i64 + 1).max(0) * (iy1 as i64 - iy0 as i64 + 1).max(0)) as usize;
        if n_cells > MAX_QUERY_CELLS {
            return false;
        }
        for ix in ix0..=ix1 {
            for iy in iy0..=iy1 {
                if let Some(list) = self.buckets.get(&(ix, iy)) {
                    for &id in list {
                        let s = &self.sweeps[id as usize];
                        if s.a[2].max(s.b[2]) >= min_depth {
                            out.push(id);
                            if out.len() > MAX_QUERY_CANDS * 4 {
                                out.sort_unstable();
                                out.dedup();
                                if out.len() > MAX_QUERY_CANDS {
                                    return false;
                                }
                            }
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        !out.is_empty() && out.len() <= MAX_QUERY_CANDS
    }

    /// Conservative inner-approximation check using a pre-filtered candidate sweep slice:
    /// returns `true` ONLY if the entire 2D disk `B(center, radius)` at depth `slice_h >= 0`
    /// is provably covered by the union of sweeps in `cands`.
    fn is_disk_cleared_with_cands(
        &self,
        center: [f64; 2],
        radius: f64,
        slice_h: f64,
        cands: &[u32],
    ) -> bool {
        if cands.is_empty() {
            return false;
        }
        let need_r = radius + XY_CLEAR_MARGIN;
        let need_h = slice_h + Z_CLEAR_MARGIN;
        // Fast path: single committed sweep contains the entire query disk.
        let mut center_covered = false;
        for &id in cands {
            let s = &self.sweeps[id as usize];
            if s.covers_disk_at(center, need_r, need_h) {
                return true;
            }
            if !center_covered && s.covers_disk_at(center, XY_CLEAR_MARGIN, need_h) {
                center_covered = true;
            }
        }
        if radius <= 1e-6 || !center_covered {
            return false;
        }
        // Union path: bounded triangle-inequality covering grid over B(center, radius).
        let target_delta = (self.min_flat_r.min(self.max_sweep_r) * 0.65).clamp(0.25, 0.70);
        let steps = ((2.0 * radius) / target_delta).ceil().clamp(2.0, 7.0) as usize;
        let delta = (2.0 * radius) / steps as f64;
        let eps = delta * std::f64::consts::FRAC_1_SQRT_2 + 1e-6;
        let sub_need_r = eps + XY_CLEAR_MARGIN;
        let overlap_r2 = (radius + eps) * (radius + eps);

        // Quick perimeter rejection: check 4 cardinal boundary points before scanning the interior grid.
        let r_edge = (radius - XY_CLEAR_MARGIN).max(0.0);
        if r_edge > 0.0 {
            for probe in [
                [center[0] + r_edge, center[1]],
                [center[0] - r_edge, center[1]],
                [center[0], center[1] + r_edge],
                [center[0], center[1] - r_edge],
            ] {
                if !cands
                    .iter()
                    .any(|&id| self.sweeps[id as usize].covers_disk_at(probe, XY_CLEAR_MARGIN, need_h))
                {
                    return false;
                }
            }
        }

        for ix in 0..steps {
            let gx = center[0] - radius + (ix as f64 + 0.5) * delta;
            for iy in 0..steps {
                let gy = center[1] - radius + (iy as f64 + 0.5) * delta;
                if dist2_xy([gx, gy], center) > overlap_r2 {
                    continue;
                }
                let covered = cands
                    .iter()
                    .any(|&id| self.sweeps[id as usize].covers_disk_at([gx, gy], sub_need_r, need_h));
                if !covered {
                    return false;
                }
            }
        }
        true
    }

    /// Conservative continuous 3D cone-envelope clearance proof for a sharp-cone V-bit moving
    /// linearly from `(a_xy, depth=da)` to `(b_xy, depth=db)` (depths positive below `z0`).
    ///
    /// Uses half-step spatial/depth padding, single O(1)-bounded spatial query per segment,
    /// and monotonic vertical slice intervals `[h_m, h_{m+1}]` (top-of-slice cutter radius
    /// checked against bottom-of-slice cleared stock).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn is_cone_segment_cleared(
        &self,
        a_xy: [f64; 2],
        da: f64,
        b_xy: [f64; 2],
        db: f64,
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        scratch: &mut Vec<u32>,
    ) -> bool {
        if !(geo.cone && geo.rt == 0.0) || self.sweeps.is_empty() {
            return false;
        }
        let d_max = da.max(db);
        if d_max <= 1e-6 {
            return true;
        }
        if d_max + Z_CLEAR_MARGIN > self.max_depth {
            return false;
        }
        let seg_xy = dist2_xy(a_xy, b_xy).sqrt();
        let seg_z = (db - da).abs();
        let n_steps = ((seg_xy / 0.50).max(seg_z / 0.30).ceil().max(1.0)) as usize;
        if n_steps > 72 {
            return false;
        }
        let pad_xy = 0.5 * seg_xy / n_steps as f64;
        let pad_z = 0.5 * seg_z / n_steps as f64;

        // Query spatial grid ONCE for the entire segment's swept top-disk AABB.
        let max_r = obs.cutter_radius_at(geo, d_max + pad_z, 0.0) + pad_xy + XY_CLEAR_MARGIN;
        let lo = [a_xy[0].min(b_xy[0]) - max_r, a_xy[1].min(b_xy[1]) - max_r];
        let hi = [a_xy[0].max(b_xy[0]) + max_r, a_xy[1].max(b_xy[1]) + max_r];
        let min_h = (da.min(db) * 0.25).max(Z_CLEAR_MARGIN);
        if !self.query_aabb_candidates(lo, hi, min_h, scratch) {
            return false;
        }

        for i in 0..=n_steps {
            let t = i as f64 / n_steps as f64;
            let p = [a_xy[0] + (b_xy[0] - a_xy[0]) * t, a_xy[1] + (b_xy[1] - a_xy[1]) * t];
            let d_eff = da + (db - da) * t + pad_z;
            if d_eff <= 1e-6 {
                continue;
            }
            // Fast path: single interval [0, d_eff] succeeds whenever a flat end mill cleared
            // the full depth down to >= d_eff across the cone's top disk.
            let top_r = obs.cutter_radius_at(geo, d_eff, 0.0) + pad_xy;
            if self.is_disk_cleared_with_cands(p, top_r, d_eff, scratch) {
                continue;
            }
            // Multi-slice monotonic proof: split [0, d_eff] into intervals [h_m, h_{m+1}].
            let n_slices = (d_eff / 0.8).ceil().clamp(2.0, 5.0) as usize;
            let mut all_slices_ok = true;
            for m in 0..n_slices {
                let h_top = d_eff * (m as f64 / n_slices as f64);
                let h_bot = d_eff * ((m + 1) as f64 / n_slices as f64);
                let r_slice = obs.cutter_radius_at(geo, d_eff, h_top) + pad_xy;
                if !self.is_disk_cleared_with_cands(p, r_slice, h_bot, scratch) {
                    all_slices_ok = false;
                    break;
                }
            }
            if !all_slices_ok {
                return false;
            }
        }
        true
    }

    /// True if every segment of `points` (with depths shifted by `z0` = 0, i.e. `z <= 0`) at the
    /// given depth cap `cap_z <= 0` is 100% proven cleared by prior committed flat sweeps.
    pub(super) fn is_path_cleared(
        &self,
        points: &[[f64; 3]],
        cap_z: f64,
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        cancel: &Cancel,
    ) -> Result<bool, GenError> {
        if !self.has_flat_sweeps || !(geo.cone && geo.rt == 0.0) || points.len() < 2 {
            return Ok(false);
        }
        if (-cap_z) + Z_CLEAR_MARGIN > self.max_flat_depth {
            return Ok(false);
        }
        let mut scratch = Vec::with_capacity(64);
        for (i, w) in points.windows(2).enumerate() {
            if i.is_multiple_of(256) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let da = (-w[0][2].max(cap_z)).max(0.0);
            let db = (-w[1][2].max(cap_z)).max(0.0);
            if !self.is_cone_segment_cleared([w[0][0], w[0][1]], da, [w[1][0], w[1][1]], db, geo, obs, &mut scratch) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Clip a `VRough` path against proven-cleared prior sweeps (e.g. committed flat-end-mill
    /// sweeps), removing sub-intervals whose ENTIRE V-bit roughing cone is already cleared while
    /// preserving every uncleared interval with a small clean entry/exit overlap (`0.25 mm`).
    ///
    /// Returns:
    /// - empty `Vec` if the entire roughing path is 100% proven cleared;
    /// - `[vp.clone()]` unchanged if nothing was proven cleared;
    /// - clipped uncleared sub-runs otherwise.
    pub(super) fn clip_rough_vpath(
        &self,
        vp: &VPath,
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        cancel: &Cancel,
    ) -> Result<Vec<VPath>, GenError> {
        if !self.has_flat_sweeps || !(geo.cone && geo.rt == 0.0) || vp.points.len() < 2 {
            return Ok(vec![vp.clone()]);
        }
        let mut scratch = Vec::with_capacity(64);
        // Subdivide long segments into <= 1.2 mm chunks so partially cleared segments trim tightly.
        let mut sub_pts: Vec<[f64; 3]> = Vec::with_capacity(vp.points.len());
        let mut sub_kinds: Vec<SegmentKind> = Vec::with_capacity(vp.seg_kinds.len());
        sub_pts.push(vp.points[0]);
        for (si, w) in vp.points.windows(2).enumerate() {
            if si.is_multiple_of(256) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let kind = vp.seg_kinds.get(si).copied().unwrap_or(SegmentKind::Roughing);
            let len = dist2_xy([w[0][0], w[0][1]], [w[1][0], w[1][1]]).sqrt();
            let pieces = (len / 1.2).ceil().clamp(1.0, 64.0) as usize;
            for k in 1..=pieces {
                let t = k as f64 / pieces as f64;
                let p = [
                    w[0][0] + (w[1][0] - w[0][0]) * t,
                    w[0][1] + (w[1][1] - w[0][1]) * t,
                    w[0][2] + (w[1][2] - w[0][2]) * t,
                ];
                sub_pts.push(p);
                sub_kinds.push(kind);
            }
        }
        let n_seg = sub_kinds.len();
        let mut keep = vec![true; n_seg];
        let mut cleared_count = 0usize;
        for si in 0..n_seg {
            if si.is_multiple_of(256) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let a = sub_pts[si];
            let b = sub_pts[si + 1];
            let da = (-a[2]).max(0.0);
            let db = (-b[2]).max(0.0);
            if self.is_cone_segment_cleared([a[0], a[1]], da, [b[0], b[1]], db, geo, obs, &mut scratch) {
                keep[si] = false;
                cleared_count += 1;
            }
        }
        if cleared_count == 0 {
            return Ok(vec![vp.clone()]);
        }
        if cleared_count == n_seg {
            return Ok(Vec::new());
        }
        // Keep one adjacent neighbor chunk (~<=1.2 mm) on each boundary between kept and dropped
        // segments so the cutter enters/exits inside proven cleared space without leaving cusps,
        // and bridge tiny 1-chunk cleared gaps to avoid extra retracts.
        let mut expanded = keep.clone();
        for si in 0..n_seg {
            if !keep[si] {
                let prev_kept = si > 0 && keep[si - 1];
                let next_kept = si + 1 < n_seg && keep[si + 1];
                if prev_kept && next_kept {
                    expanded[si] = true;
                }
            }
        }
        // Extract contiguous kept runs.
        let is_closed = vp.is_closed();
        let mut runs: Vec<(bool, bool, CutPath, Vec<SegmentKind>)> = Vec::new();
        let mut cur: Option<(bool, CutPath, Vec<SegmentKind>)> = None;
        for si in 0..n_seg {
            if expanded[si] {
                match &mut cur {
                    Some((_, pts, kinds)) => {
                        pts.push(sub_pts[si + 1]);
                        kinds.push(sub_kinds[si]);
                    }
                    None => {
                        cur = Some((si == 0, vec![sub_pts[si], sub_pts[si + 1]], vec![sub_kinds[si]]));
                    }
                }
                if si + 1 == n_seg {
                    if let Some((ts, pts, kinds)) = cur.take() {
                        runs.push((ts, true, pts, kinds));
                    }
                }
            } else if let Some((ts, pts, kinds)) = cur.take() {
                runs.push((ts, false, pts, kinds));
            }
        }
        if let Some((ts, pts, kinds)) = cur.take() {
            runs.push((ts, false, pts, kinds));
        }
        // Merge across seam if the original path was closed and both start & end were kept.
        if is_closed && runs.len() >= 2 && runs[0].0 && runs.last().unwrap().1 {
            let (_, _, first_pts, first_kinds) = runs.remove(0);
            let (_, _, mut last_pts, mut last_kinds) = runs.pop().unwrap();
            if first_pts.len() >= 2 {
                last_pts.extend_from_slice(&first_pts[1..]);
                last_kinds.extend_from_slice(&first_kinds);
            }
            runs.push((false, false, last_pts, last_kinds));
        }
        let mut out = Vec::with_capacity(runs.len());
        for (_, _, pts, kinds) in runs {
            if pts.len() < 2 {
                continue;
            }
            let closed_run = is_closed
                && (pts[0][0] - pts.last().unwrap()[0]).abs() <= 1e-6
                && (pts[0][1] - pts.last().unwrap()[1]).abs() <= 1e-6
                && (pts[0][2] - pts.last().unwrap()[2]).abs() <= 1e-6;
            // For open sub-runs of a roughing pass, reversal is legal (WallPerimeter roughing sub-runs
            // are roughing only, not final finish walls).
            let rev = if closed_run { false } else { vp.reversible || vp.role == PathRole::WallPerimeter };
            out.push(VPath::with_provenance(pts, kinds, vp.role, vp.stage, rev));
        }
        Ok(out)
    }

    /// Filter a `VRough` level's `StageTask` list against proven-cleared committed flat sweeps.
    pub(super) fn filter_rough_tasks(
        &self,
        tasks: &[StageTask],
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        cancel: &Cancel,
    ) -> Result<Vec<StageTask>, GenError> {
        if !self.has_flat_sweeps || !(geo.cone && geo.rt == 0.0) {
            return Ok(tasks.to_vec());
        }
        let mut out = Vec::with_capacity(tasks.len());
        for (i, task) in tasks.iter().enumerate() {
            if i.is_multiple_of(64) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let clipped = self.clip_rough_vpath(&task.primary, geo, obs, cancel)?;
            if clipped.is_empty() {
                continue;
            }
            if clipped.len() == 1 && clipped[0].points.len() == task.primary.points.len() {
                // Unchanged: keep the task's DFS baseline too.
                out.push(task.clone());
            } else {
                for vp in clipped {
                    out.push(StageTask::single(vp));
                }
            }
        }
        Ok(out)
    }

    /// Search for a proven-safe backtrack waypoint path along already-committed V-bit edges.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn find_backtrack_path(
        &self,
        from: [f64; 3],
        to: [f64; 3],
        z0: f64,
        boundary: &Boundary,
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        scratch: &mut Vec<u32>,
    ) -> Option<Vec<[f64; 3]>> {
        if !(geo.cone && geo.rt == 0.0) || self.traversed.edge_count() == 0 {
            return None;
        }
        self.traversed.find_path(from, to, z0, boundary, geo, obs, self, scratch)
    }
}

// ---------------------------------------------------------------------------
// TraversedGraph: already-committed V-bit edges for safe medial-edge links
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct TravNode {
    xy: [f64; 2],
    /// Maximum committed depth (>= 0) recorded at this vertex.
    max_depth: f64,
}

#[derive(Clone, Copy, Debug)]
struct TravEdge {
    to: u32,
    /// Minimum committed depth (>= 0) along the edge (safe ceiling depth to travel).
    min_depth: f64,
    len_xy: f64,
}

struct TraversedGraph {
    nodes: Vec<TravNode>,
    adj: Vec<Vec<TravEdge>>,
    key_to_node: HashMap<(i32, i32), u32>,
    /// Spatial buckets (4 mm cells) for quick nearest-vertex lookup.
    spatial: HashMap<(i32, i32), Vec<u32>>,
    /// Rollback logs for zero-clone speculative scoring.
    node_keys: Vec<(i32, i32)>,
    edge_log: Vec<(u32, u32)>,
    node_depth_log: Vec<(u32, f64)>,
    edge_depth_log: Vec<(u32, u32, f64)>,
    edges_total: usize,
}

impl TraversedGraph {
    fn new() -> Self {
        Self {
            nodes: Vec::new(),
            adj: Vec::new(),
            key_to_node: HashMap::new(),
            spatial: HashMap::new(),
            node_keys: Vec::new(),
            edge_log: Vec::new(),
            node_depth_log: Vec::new(),
            edge_depth_log: Vec::new(),
            edges_total: 0,
        }
    }

    #[inline]
    fn node_count(&self) -> usize {
        self.nodes.len()
    }

    #[inline]
    fn edge_count(&self) -> usize {
        self.edges_total
    }

    #[inline]
    fn vkey(xy: [f64; 2]) -> (i32, i32) {
        ((xy[0] * 50.0).round() as i32, (xy[1] * 50.0).round() as i32)
    }

    #[inline]
    fn skey(xy: [f64; 2]) -> (i32, i32) {
        ((xy[0] / 4.0).floor() as i32, (xy[1] / 4.0).floor() as i32)
    }

    fn intern(&mut self, xy: [f64; 2], depth: f64, record_log: bool) -> u32 {
        let key = Self::vkey(xy);
        if let Some(&id) = self.key_to_node.get(&key) {
            if depth > self.nodes[id as usize].max_depth {
                if record_log {
                    self.node_depth_log.push((id, self.nodes[id as usize].max_depth));
                }
                self.nodes[id as usize].max_depth = depth;
            }
            return id;
        }
        let id = self.nodes.len() as u32;
        self.nodes.push(TravNode { xy, max_depth: depth });
        self.adj.push(Vec::new());
        self.key_to_node.insert(key, id);
        self.node_keys.push(key);
        self.spatial.entry(Self::skey(xy)).or_default().push(id);
        id
    }

    fn add_edge(&mut self, a_xy: [f64; 2], da: f64, b_xy: [f64; 2], db: f64, record_log: bool) {
        if self.edges_total >= MAX_TRAVERSED_EDGES {
            return;
        }
        let u = self.intern(a_xy, da, record_log);
        let v = self.intern(b_xy, db, record_log);
        if u == v {
            return;
        }
        let len_xy = dist2_xy(self.nodes[u as usize].xy, self.nodes[v as usize].xy).sqrt();
        if len_xy <= 1e-6 {
            return;
        }
        let min_depth = da.min(db);
        // Avoid duplicating an identical (u, v) edge with <= min_depth.
        if let Some(e) = self.adj[u as usize].iter_mut().find(|e| e.to == v) {
            if min_depth > e.min_depth {
                if record_log {
                    self.edge_depth_log.push((u, v, e.min_depth));
                }
                e.min_depth = min_depth;
                if let Some(rev) = self.adj[v as usize].iter_mut().find(|e| e.to == u) {
                    rev.min_depth = min_depth;
                }
            }
            return;
        }
        self.adj[u as usize].push(TravEdge { to: v, min_depth, len_xy });
        self.adj[v as usize].push(TravEdge { to: u, min_depth, len_xy });
        self.edge_log.push((u, v));
        self.edges_total += 1;
    }

    fn rollback(&mut self, prev_nodes: usize, prev_edges: usize, prev_nd_log: usize, prev_ed_log: usize) {
        while self.edge_depth_log.len() > prev_ed_log {
            let (u, v, old_d) = self.edge_depth_log.pop().unwrap();
            if let Some(e) = self.adj[u as usize].iter_mut().find(|e| e.to == v) {
                e.min_depth = old_d;
            }
            if let Some(rev) = self.adj[v as usize].iter_mut().find(|e| e.to == u) {
                rev.min_depth = old_d;
            }
        }
        while self.edge_log.len() > prev_edges {
            let (u, v) = self.edge_log.pop().unwrap();
            if (u as usize) < self.adj.len() {
                self.adj[u as usize].pop();
            }
            if (v as usize) < self.adj.len() {
                self.adj[v as usize].pop();
            }
        }
        self.edges_total = prev_edges;
        while self.node_depth_log.len() > prev_nd_log {
            let (id, old_d) = self.node_depth_log.pop().unwrap();
            if (id as usize) < self.nodes.len() {
                self.nodes[id as usize].max_depth = old_d;
            }
        }
        while self.nodes.len() > prev_nodes {
            let n = self.nodes.pop().unwrap();
            self.adj.pop();
            let key = self.node_keys.pop().unwrap();
            self.key_to_node.remove(&key);
            if let Some(bucket) = self.spatial.get_mut(&Self::skey(n.xy)) {
                bucket.pop();
            }
        }
    }

    fn nearest_node(&self, xy: [f64; 2], max_dist: f64) -> Option<u32> {
        let (cx, cy) = Self::skey(xy);
        let max_d2 = max_dist * max_dist;
        let mut best: Option<(u32, f64)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(ids) = self.spatial.get(&(cx + dx, cy + dy)) else { continue };
                for &id in ids {
                    let d2 = dist2_xy(xy, self.nodes[id as usize].xy);
                    if d2 <= max_d2 && best.is_none_or(|(bid, bd2)| d2 < bd2 - 1e-12 || ((d2 - bd2).abs() <= 1e-12 && id < bid)) {
                        best = Some((id, d2));
                    }
                }
            }
        }
        best.map(|(id, _)| id)
    }

    #[allow(clippy::too_many_arguments)]
    fn find_path(
        &self,
        from: [f64; 3],
        to: [f64; 3],
        z0: f64,
        boundary: &Boundary,
        geo: &ToolGeo,
        obs: &ObstacleChecker<'_>,
        stock: &StockEvidence,
        scratch: &mut Vec<u32>,
    ) -> Option<Vec<[f64; 3]>> {
        let start_node = self.nearest_node([from[0], from[1]], 1.0)?;
        let goal_node = self.nearest_node([to[0], to[1]], 1.0)?;
        if start_node == goal_node {
            return None;
        }
        // Bounded Dijkstra over already-committed medial edges.
        #[derive(Clone, Copy)]
        struct State {
            dist: f64,
            node: u32,
        }
        impl PartialEq for State {
            fn eq(&self, other: &Self) -> bool {
                self.node == other.node && self.dist.to_bits() == other.dist.to_bits()
            }
        }
        impl Eq for State {}
        impl Ord for State {
            fn cmp(&self, other: &Self) -> Ordering {
                other.dist.total_cmp(&self.dist).then_with(|| other.node.cmp(&self.node))
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let mut dist: HashMap<u32, f64> = HashMap::new();
        let mut prev: HashMap<u32, u32> = HashMap::new();
        let mut heap = BinaryHeap::new();
        dist.insert(start_node, 0.0);
        heap.push(State { dist: 0.0, node: start_node });

        let mut pops = 0usize;
        let mut found = false;
        while let Some(State { dist: d, node: u }) = heap.pop() {
            pops += 1;
            if pops > MAX_GRAPH_LINK_POPS {
                return None;
            }
            if u == goal_node {
                found = true;
                break;
            }
            if d > dist.get(&u).copied().unwrap_or(f64::INFINITY) + 1e-12 {
                continue;
            }
            for e in &self.adj[u as usize] {
                let nd = d + e.len_xy;
                if nd > MAX_BACKTRACK_LEN_MM {
                    continue;
                }
                if nd + 1e-9 < dist.get(&e.to).copied().unwrap_or(f64::INFINITY) {
                    dist.insert(e.to, nd);
                    prev.insert(e.to, u);
                    heap.push(State { dist: nd, node: e.to });
                }
            }
        }
        if !found {
            return None;
        }
        // Reconstruct node sequence start_node -> ... -> goal_node.
        let mut chain = vec![goal_node];
        let mut cur = goal_node;
        while cur != start_node {
            cur = *prev.get(&cur)?;
            chain.push(cur);
        }
        chain.reverse();

        // Assign safe already-cleared travel Z at each waypoint (never deeper than the
        // node's committed depth minus Z_CLEAR_MARGIN, and <= z0 - 0.05).
        let mut waypoints: Vec<[f64; 3]> = Vec::with_capacity(chain.len() + 2);
        let safe_z = |depth: f64| -> f64 {
            let d = (depth - Z_CLEAR_MARGIN).max(0.0);
            (z0 - d).min(z0 - 0.05)
        };
        let first_n = self.nodes[chain[0] as usize];
        let first_z = safe_z(first_n.max_depth).max(from[2]);
        if dist2_xy([from[0], from[1]], first_n.xy) > 1e-6 {
            let d_hop = (z0 - first_z).max(0.0);
            if !obs.seg_clear_of_obstacles(from, [from[0], from[1], first_z])
                || !obs.seg_clear_of_obstacles([from[0], from[1], first_z], [first_n.xy[0], first_n.xy[1], first_z])
                || !obs.boundary_permits_with_shank(boundary, geo, [from[0], from[1]], d_hop, first_n.xy, d_hop)
                || !stock.is_cone_segment_cleared([from[0], from[1]], d_hop, first_n.xy, d_hop, geo, obs, scratch)
            {
                return None;
            }
        }
        waypoints.push([first_n.xy[0], first_n.xy[1], first_z]);
        for pair in chain.windows(2) {
            let u = self.nodes[pair[0] as usize];
            let v = self.nodes[pair[1] as usize];
            let edge = self.adj[pair[0] as usize].iter().find(|e| e.to == pair[1])?;
            let z_edge = safe_z(edge.min_depth);
            let p_prev = *waypoints.last().unwrap();
            let p_next = [v.xy[0], v.xy[1], z_edge];
            // Validate obstacle + boundary + cone clearance along each edge.
            let d_u = (z0 - p_prev[2]).max(0.0);
            let d_v = (z0 - p_next[2]).max(0.0);
            if !obs.seg_clear_of_obstacles(p_prev, p_next)
                || !obs.boundary_permits_with_shank(boundary, geo, u.xy, d_u, v.xy, d_v)
            {
                return None;
            }
            waypoints.push(p_next);
        }
        let last_p = *waypoints.last().unwrap();
        if dist2_xy([last_p[0], last_p[1]], [to[0], to[1]]) > 1e-6 {
            let z_end = last_p[2].max(to[2]).min(z0 - 0.05);
            let d_end = (z0 - z_end).max(0.0);
            if !obs.seg_clear_of_obstacles(last_p, [last_p[0], last_p[1], z_end])
                || !obs.seg_clear_of_obstacles([last_p[0], last_p[1], z_end], [to[0], to[1], z_end])
                || !obs.boundary_permits_with_shank(boundary, geo, [last_p[0], last_p[1]], d_end, [to[0], to[1]], d_end)
                || !stock.is_cone_segment_cleared([last_p[0], last_p[1]], d_end, [to[0], to[1]], d_end, geo, obs, scratch)
            {
                return None;
            }
            waypoints.push([to[0], to[1], z_end]);
        }
        Some(waypoints)
    }
}

// ---------------------------------------------------------------------------
// Machine-time-based transition selection
// ---------------------------------------------------------------------------

/// Chosen legal transition from `cur` to the XY of `entry` (stopping ready to plunge to `entry[2]`).
#[derive(Clone, Debug)]
pub(super) enum Transition {
    /// Direct stay-down feed link at `link_z < z0` (`G1`).
    StayDown { link_z: f64 },
    /// Backtrack along already-traversed medial edges (`G1`).
    MedialBacktrack { waypoints: Vec<[f64; 3]> },
    /// Validated partial retract + horizontal feed traverse at `z_partial` (`G1`, never `G0` rapid).
    PartialRetract { z_partial: f64 },
    /// Fallback: full safe-Z retract + rapid XY (`G0`).
    FullRetract,
}

impl Transition {
    /// Approximate transition time (minutes) including lift, XY traverse, approach, and plunge
    /// down to `entry[2]` using the same `MotionCost` physics.
    pub(super) fn estimate_min(
        &self,
        cur: [f64; 3],
        entry: [f64; 3],
        cost: &MotionCost,
        tool: &Tool,
    ) -> f64 {
        match self {
            Transition::StayDown { link_z } => {
                let mut t = 0.0;
                let mut pos = cur;
                if pos[2] < *link_z {
                    let lift_to = [pos[0], pos[1], *link_z];
                    t += cost.move_min(pos, lift_to, false, tool.plunge);
                    pos = lift_to;
                }
                let xy_to = [entry[0], entry[1], pos[2]];
                t += cost.move_min(pos, xy_to, false, tool.feed);
                t += cost.plunge_from_min(xy_to, entry[2]);
                t
            }
            Transition::MedialBacktrack { waypoints } => {
                let mut t = 0.0;
                let mut pos = cur;
                for &wp in waypoints {
                    let fd = if (wp[0] - pos[0]).abs() <= 1e-9 && (wp[1] - pos[1]).abs() <= 1e-9 {
                        tool.plunge
                    } else {
                        cut_feed(pos, wp, tool)
                    };
                    t += cost.move_min(pos, wp, false, fd);
                    pos = wp;
                }
                t += cost.plunge_from_min(pos, entry[2]);
                t
            }
            Transition::PartialRetract { z_partial } => {
                let mut t = 0.0;
                let mut pos = cur;
                if pos[2] < *z_partial {
                    let lift_to = [pos[0], pos[1], *z_partial];
                    t += cost.move_min(pos, lift_to, false, tool.feed);
                    pos = lift_to;
                }
                let xy_to = [entry[0], entry[1], pos[2]];
                t += cost.move_min(pos, xy_to, false, tool.feed);
                t += cost.plunge_from_min(xy_to, entry[2]);
                t
            }
            Transition::FullRetract => cost.full_retract_min(cur, [entry[0], entry[1]], entry[2]),
        }
    }

    /// Emit the chosen transition moves (up to XY alignment; caller emits stepped plunge to `entry[2]`).
    pub(super) fn emit<S: super::route::MoveSink>(
        &self,
        sink: &mut S,
        entry_xy: [f64; 2],
        sz: f64,
        tool: &Tool,
    ) {
        match self {
            Transition::StayDown { link_z } => {
                if sink.cur()[2] < *link_z {
                    sink.feed(None, None, Some(*link_z), tool.plunge, MoveKind::Link);
                }
                sink.feed(Some(entry_xy[0]), Some(entry_xy[1]), None, tool.feed, MoveKind::Link);
            }
            Transition::MedialBacktrack { waypoints } => {
                for &wp in waypoints {
                    let cur = sink.cur();
                    if (wp[0] - cur[0]).abs() <= 1e-9 && (wp[1] - cur[1]).abs() <= 1e-9 {
                        if (wp[2] - cur[2]).abs() > 1e-9 {
                            sink.feed(None, None, Some(wp[2]), tool.plunge, MoveKind::Link);
                        }
                    } else {
                        let fd = cut_feed(cur, wp, tool);
                        sink.feed(Some(wp[0]), Some(wp[1]), Some(wp[2]), fd, MoveKind::Link);
                    }
                }
            }
            Transition::PartialRetract { z_partial } => {
                if sink.cur()[2] < *z_partial {
                    sink.feed(None, None, Some(*z_partial), tool.feed, MoveKind::Link);
                }
                sink.feed(Some(entry_xy[0]), Some(entry_xy[1]), None, tool.feed, MoveKind::Link);
            }
            Transition::FullRetract => {
                sink.rapid(None, None, Some(sz), MoveKind::Retract);
                sink.rapid(Some(entry_xy[0]), Some(entry_xy[1]), None, MoveKind::Approach);
            }
        }
    }
}

/// Evaluate all legal transition candidates from `cur` to `entry` and return the fastest
/// proven-safe option according to `MotionCost`.
#[allow(clippy::too_many_arguments)]
pub(super) fn select_transition(
    cur: [f64; 3],
    entry: [f64; 3],
    allow_link: bool,
    link_step_sq: f64,
    z0: f64,
    pass_depth: f64,
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    cost: &MotionCost,
    obs: &ObstacleChecker<'_>,
    stock: &StockEvidence,
    allow_backtrack: bool,
    scratch: &mut Vec<u32>,
) -> Transition {
    let here = [cur[0], cur[1]];
    let target = [entry[0], entry[1]];
    let d2 = dist2_xy(here, target);
    let mut best = Transition::FullRetract;
    let mut best_t = best.estimate_min(cur, entry, cost, tool);

    // 1. Legacy short stay-down link (<= link_step), now also clamp/holder checked.
    let in_cavity = cur[2] < z0 - 1e-6;
    if allow_link && in_cavity && d2 <= link_step_sq {
        let link_z = cur[2].max(entry[2]).max(z0 - pass_depth);
        let radius = geo.r_at((z0 - link_z).max(0.0));
        if link_z < z0
            && boundary.permits_flat(here, target, radius)
            && obs.seg_clear_of_clamps(cur, [here[0], here[1], link_z])
            && obs.seg_clear_of_clamps([here[0], here[1], link_z], [target[0], target[1], link_z])
            && obs.seg_clear_of_clamps([target[0], target[1], link_z], entry)
        {
            let cand = Transition::StayDown { link_z };
            let t = cand.estimate_min(cur, entry, cost, tool);
            if t + 1e-9 < best_t {
                best_t = t;
                best = cand;
            }
        }
    }

    // 2. Direct stay-down feed link through proven cleared stock (removes fixed 0.45 mm cap).
    let sharp = geo.cone && geo.rt == 0.0;
    if allow_link && in_cavity && sharp && stock.has_sweeps() && d2 <= 90.0 * 90.0 {
        let deepest_z = cur[2].max(entry[2]).min(z0 - 0.05);
        // Probe up to 4 candidate depths: deepest_z, any shallower committed flat layer, and z0 - 0.1.
        let mut z_probes = [f64::NAN; 5];
        let mut n_probes = 0usize;
        let mut push_probe = |z: f64| {
            if z < z0 - 0.02 && n_probes < z_probes.len() && !z_probes[..n_probes].iter().any(|&p| (p - z).abs() < 0.05) {
                z_probes[n_probes] = z;
                n_probes += 1;
            }
        };
        push_probe(deepest_z);
        for &fd in stock.flat_depths().iter().rev() {
            let z_fd = z0 - (fd - Z_CLEAR_MARGIN - 0.05).max(0.05);
            if z_fd >= deepest_z {
                push_probe(z_fd);
                break;
            }
        }
        if deepest_z < z0 - pass_depth {
            push_probe(z0 - pass_depth);
        }
        push_probe(z0 - 0.10);

        for &link_z in &z_probes[..n_probes] {
            let cand = Transition::StayDown { link_z };
            let t = cand.estimate_min(cur, entry, cost, tool);
            if t + 1e-9 >= best_t {
                continue;
            }
            let d_link = (z0 - link_z).max(0.0);
            if obs.seg_clear_of_obstacles(cur, [here[0], here[1], link_z])
                && obs.seg_clear_of_obstacles([here[0], here[1], link_z], [target[0], target[1], link_z])
                && obs.seg_clear_of_obstacles([target[0], target[1], link_z], entry)
                && obs.boundary_permits_with_shank(boundary, geo, here, d_link, target, d_link)
                && stock.is_cone_segment_cleared(here, d_link, target, d_link, geo, obs, scratch)
            {
                best_t = t;
                best = cand;
                break; // Deepest legal probe is already minimal Z lift.
            }
        }
    }

    // 3. Backtrack along previously traversed medial edges (when direct link is blocked/slower).
    if allow_link && in_cavity && allow_backtrack && sharp && d2 > link_step_sq && d2 <= MAX_BACKTRACK_LEN_MM * MAX_BACKTRACK_LEN_MM {
        let lb_xy = cost.move_min(cur, [target[0], target[1], cur[2]], false, tool.feed)
            + cost.plunge_from_min([target[0], target[1], cur[2]], entry[2]);
        if lb_xy + 1e-9 < best_t {
            if let Some(waypoints) = stock.find_backtrack_path(cur, entry, z0, boundary, geo, obs, scratch) {
                let cand = Transition::MedialBacktrack { waypoints };
                let t = cand.estimate_min(cur, entry, cost, tool);
                if t + 1e-9 < best_t {
                    best_t = t;
                    best = cand;
                }
            }
        }
    }

    // 4. Validated above-stock partial retract + horizontal feed traverse (G1, never G0 rapid).
    if allow_link {
        if let Some(z_partial) = obs.above_stock_partial_z() {
            if cur[2] < z_partial - 1e-6 {
                let cand = Transition::PartialRetract { z_partial };
                let t = cand.estimate_min(cur, entry, cost, tool);
                if t + 1e-9 < best_t
                    && obs.seg_clear_of_obstacles(cur, [here[0], here[1], z_partial])
                    && obs.seg_clear_of_obstacles([here[0], here[1], z_partial], [target[0], target[1], z_partial])
                    && obs.seg_clear_of_obstacles([target[0], target[1], z_partial], entry)
                {
                    best = cand;
                }
            }
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::Path;
    use crate::shapes;
    use crate::toolpath::geom::S;
    use crate::toolpath::oppath::Seg;

    fn test_tool() -> Tool {
        Tool {
            id: "v90".into(),
            name: "90 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 16.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 2.0,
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
        }
    }

    fn test_project_and_machine() -> (ProjectData, Machine) {
        let mut d = shapes::blank_project().data;
        d.stock.w = 120.0;
        d.stock.h = 120.0;
        d.stock.t = 15.0;
        let m = Machine {
            x: 300.0,
            y: 300.0,
            z: 80.0,
            rapid: 3000.0,
            tsc: 1.0,
            accel: Some(300.0),
            accel_y: Some(300.0),
            accel_z: Some(100.0),
            rate: Some(3000.0),
            rate_y: Some(3000.0),
            rate_z: Some(800.0),
            junction: Some(0.01),
            ..Machine::default()
        };
        (d, m)
    }

    #[test]
    fn union_of_flat_sweeps_proves_wide_cone_clear_and_rejects_uncut_gap() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs = ObstacleChecker::new(&d, &m, &tool, 0.0, 5.0);
        let mut stock = StockEvidence::new();

        // Three parallel 3 mm flat-mill passes (radius 1.5 mm) spaced 1.4 mm apart at z = -3.0.
        let mut items = Vec::new();
        for &y in &[10.0, 11.4, 12.8, 14.2] {
            items.push(Item::Move(Seg::new(true, [Some(5.0), Some(y), Some(5.0)], 0.0, MoveKind::Approach, 1, false)));
            items.push(Item::Move(Seg::new(false, [None, None, Some(-3.0)], 400.0, MoveKind::Plunge, 1, false)));
            items.push(Item::Move(Seg::new(false, [Some(40.0), Some(y), None], 1200.0, MoveKind::Cut, 1, false)));
            items.push(Item::Move(Seg::new(true, [None, None, Some(5.0)], 0.0, MoveKind::Retract, 1, false)));
        }
        stock.record_committed_flat_moves(&items, [0.0, 0.0, 5.0], 0.0, 1.5);

        let mut scratch = Vec::new();
        // A 90° V-bit at depth 2.5 mm has top radius 2.5 mm (> single 1.5 mm flat mill radius!),
        // spanning y in [9.6, 14.6] — strictly inside the union [8.5, 15.7] down to z = -3.0!
        assert!(
            stock.is_cone_segment_cleared([10.0, 12.1], 2.5, [30.0, 12.1], 2.5, &geo, &obs, &mut scratch),
            "union of overlapping flat sweeps must prove 2.5 mm cone clear"
        );
        // Depth 3.05 mm exceeds flat-cleared depth 3.0 -> must be rejected!
        assert!(
            !stock.is_cone_segment_cleared([10.0, 12.1], 3.05, [30.0, 12.1], 3.05, &geo, &obs, &mut scratch),
            "deeper than flat-cleared depth must fail proof"
        );
        // Reaching outside y = 15.7 (e.g. y = 14.5 with r = 2.0 reaches 16.5) -> must be rejected!
        assert!(
            !stock.is_cone_segment_cleared([10.0, 14.5], 2.0, [30.0, 14.5], 2.0, &geo, &obs, &mut scratch),
            "cone extending beyond swept flat band must fail proof"
        );
    }

    #[test]
    fn obstacle_checker_rejects_clamp_holder_and_unknown_holder() {
        let (mut d, mut m) = test_project_and_machine();
        let tool = test_tool();
        // Place a clamp directly across x = 20..30, y = 5..25, height = 8.0 mm.
        d.clamps.push(Clamp { x: 20.0, y: 5.0, w: 10.0, h: 20.0, height: 8.0 });
        let obs = ObstacleChecker::new(&d, &m, &tool, 0.0, 15.0);
        assert!(obs.obstacles_known);
        assert!(!obs.seg_clear_of_obstacles([10.0, 15.0, 1.0], [40.0, 15.0, 1.0]), "cutter hits clamp");
        assert!(obs.seg_clear_of_obstacles([10.0, 15.0, 10.0], [40.0, 15.0, 10.0]), "clears clamp above height");

        // Enable a wide holder (dia 40 mm, stick-out 10 mm) with tall clamp (height 18 mm):
        // tip at z = 10 mm has holder underside at z = 20 mm > 18 mm (ok),
        // tip at z = 7 mm has holder underside at z = 17 mm <= 18 mm (collision!).
        let mut short_tool = tool.clone();
        short_tool.stick = 10.0;
        d.clamps[0].height = 18.0;
        m.holder_on = true;
        m.holder = Some(40.0);
        let obs_h = ObstacleChecker::new(&d, &m, &short_tool, 0.0, 25.0);
        assert!(obs_h.obstacles_known);
        assert!(!obs_h.seg_clear_of_obstacles([0.0, 35.0, 7.0], [50.0, 35.0, 7.0]), "wide holder hits nearby clamp");
        assert!(obs_h.seg_clear_of_obstacles([0.0, 35.0, 10.0], [50.0, 35.0, 10.0]), "holder clears above clamp");

        // Missing holder diameter when holder_on == true must mark obstacles unknown and refuse.
        m.holder = None;
        let obs_unknown = ObstacleChecker::new(&d, &m, &short_tool, 0.0, 25.0);
        assert!(!obs_unknown.obstacles_known);
        assert!(!obs_unknown.seg_clear_of_obstacles([0.0, 80.0, 1.0], [10.0, 80.0, 1.0]));
    }

    #[test]
    fn checkpoint_rollback_leaves_no_future_sweep_leakage() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs = ObstacleChecker::new(&d, &m, &tool, 0.0, 5.0);
        let mut stock = StockEvidence::new();
        let mut scratch = Vec::new();

        let cp = stock.checkpoint();
        stock.record_v_move([10.0, 10.0, -4.0], [30.0, 10.0, -4.0], 0.0, &geo);
        assert!(stock.is_cone_segment_cleared([12.0, 10.0], 2.0, [28.0, 10.0], 2.0, &geo, &obs, &mut scratch));
        stock.rollback(cp);
        assert!(!stock.has_sweeps());
        assert!(!stock.is_cone_segment_cleared([12.0, 10.0], 2.0, [28.0, 10.0], 2.0, &geo, &obs, &mut scratch));
    }

    #[test]
    fn traversed_graph_routes_around_island_when_direct_link_blocked() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs = ObstacleChecker::new(&d, &m, &tool, 0.0, 5.0);
        let s = S as i64;
        // Outer 40x40 square with central 12x12 island blocking direct line from (8,20) to (32,20).
        let outer: Path = vec![[0, 0], [40 * s, 0], [40 * s, 40 * s], [0, 40 * s]];
        let island: Path = vec![[14 * s, 14 * s], [14 * s, 26 * s], [26 * s, 26 * s], [26 * s, 14 * s]];
        let boundary = Boundary::new(&[outer, island]);

        let mut stock = StockEvidence::new();
        // Record committed V-bit groove going around the top of the island at z = -3.0 (total length 44 mm <= 60 mm).
        let pts = [[8.0, 20.0, -3.0], [8.0, 32.0, -3.0], [32.0, 32.0, -3.0], [32.0, 20.0, -3.0]];
        for w in pts.windows(2) {
            stock.record_v_move(w[0], w[1], 0.0, &geo);
        }
        let mut scratch = Vec::new();
        assert!(
            !obs.boundary_permits_with_shank(&boundary, &geo, [8.0, 20.0], 2.0, [32.0, 20.0], 2.0),
            "direct segment crosses island"
        );
        let path = stock
            .find_backtrack_path([8.0, 20.0, -2.0], [32.0, 20.0, -2.0], 0.0, &boundary, &geo, &obs, &mut scratch)
            .expect("must find backtrack path around island");
        assert!(path.len() >= 3 && path.iter().any(|p| p[1] > 30.0));
    }
}
