//! Endpoint-aware path routing, closed-loop entry rotation, machine-time transition
//! scoring, and deterministic bounded search for V-carve toolpaths.
use super::medial::{Boundary, CutPath};
use crate::model::{Machine, Tool};
use crate::motion::{cap_speed, retime, Motion, Rates};
use crate::moves::Move;
use crate::toolpath::geom::{dist2, nearest_order};
use crate::toolpath::oppath::{Cancel, GenError, Item, MoveKind, PathBuilder};
use crate::toolpath::ToolGeo;
use std::collections::BTreeMap;

/// Semantic role of a prepared V-carve polyline for Phase 2 depth-stage planning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PathRole {
    /// Variable-depth medial engraving trajectory (roughed only where d_f > P, finished completely).
    Medial,
    /// Capped floor perimeter contour (finished in VFinish with preserved winding).
    WallPerimeter,
    /// Interior/residual floor clearing ring (finished once in FloorFinish before VFinish).
    FloorInterior,
    /// Constant-depth offset fallback contour (nonlinear profile or unavailable medial axis).
    OffsetFallback,
}

/// A single V-carve polyline prepared for routing.
#[derive(Clone, Debug)]
pub(super) struct VPath {
    pub(super) points: CutPath,
    pub(super) role: PathRole,
    /// True for open medial trajectories that may legally be cut in either direction.
    /// False for closed contours (climb/conventional winding must be preserved).
    pub(super) reversible: bool,
}

impl VPath {
    #[cfg(test)]
    pub(super) fn new(points: CutPath, reversible: bool) -> Self {
        Self::with_role(points, PathRole::Medial, reversible)
    }

    pub(super) fn with_role(points: CutPath, role: PathRole, reversible: bool) -> Self {
        let closed = points.len() >= 2 && points.first() == points.last();
        Self { points, role, reversible: reversible && !closed }
    }

    pub(super) fn is_closed(&self) -> bool {
        self.points.len() >= 2 && self.points.first() == self.points.last()
    }

    pub(super) fn max_depth(&self) -> f64 {
        self.points.iter().map(|p| -p[2]).fold(0.0_f64, f64::max)
    }

    pub(super) fn passes(&self, pass_depth: f64) -> usize {
        (self.max_depth() / pass_depth - 1e-9).ceil().max(1.0) as usize
    }

    pub(super) fn bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.points.len() * std::mem::size_of::<[f64; 3]>()
    }
}

/// Entry choice on a closed polyline (exact vertex or collinear interior point on an edge).
#[derive(Clone, Copy, Debug)]
pub(super) struct ClosedEntry {
    pub(super) edge: usize,
    pub(super) t: f64,
    pub(super) pt: [f64; 3],
}

/// Rotate a closed polyline (`pts.first() == pts.last()`) to start and end at `entry`,
/// preserving exact winding, closure, and swept 3D geometry.
pub(super) fn rotate_closed(pts: &[[f64; 3]], entry: ClosedEntry) -> CutPath {
    let n = pts.len().saturating_sub(1);
    if n < 2 {
        return pts.to_vec();
    }
    if entry.t <= 1e-5 {
        let start = entry.edge % n;
        if start == 0 {
            return pts.to_vec();
        }
        let mut out = Vec::with_capacity(pts.len());
        out.extend_from_slice(&pts[start..n]);
        out.extend_from_slice(&pts[..=start]);
        return out;
    }
    if entry.t >= 1.0 - 1e-5 {
        let start = (entry.edge + 1) % n;
        if start == 0 {
            return pts.to_vec();
        }
        let mut out = Vec::with_capacity(pts.len());
        out.extend_from_slice(&pts[start..n]);
        out.extend_from_slice(&pts[..=start]);
        return out;
    }
    let e = entry.edge % n;
    let mut out = Vec::with_capacity(pts.len() + 1);
    out.push(entry.pt);
    out.extend_from_slice(&pts[(e + 1)..n]);
    out.extend_from_slice(&pts[..=e]);
    out.push(entry.pt);
    out
}

/// Closest point on a closed polyline to `target_xy`, with deterministic tie-breaking.
pub(super) fn best_closed_entry(pts: &[[f64; 3]], target_xy: [f64; 2]) -> ClosedEntry {
    let n = pts.len().saturating_sub(1);
    let mut best = ClosedEntry { edge: 0, t: 0.0, pt: pts[0] };
    let mut best_d2 = dist2([pts[0][0], pts[0][1]], target_xy);
    // Prefer exact vertices unless an interior projection is strictly closer by > 0.05 mm.
    for i in 1..n {
        let d2 = dist2([pts[i][0], pts[i][1]], target_xy);
        if d2 < best_d2 - 1e-12 {
            best_d2 = d2;
            best = ClosedEntry { edge: i, t: 0.0, pt: pts[i] };
        }
    }
    let best_v_dist = best_d2.sqrt();
    let mut best_edge = best;
    let mut best_edge_d2 = best_d2;
    for i in 0..n {
        let a = pts[i];
        let b = pts[i + 1];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        if l2 <= 1e-12 {
            continue;
        }
        let t = (((target_xy[0] - a[0]) * dx + (target_xy[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
        if t <= 1e-4 || t >= 1.0 - 1e-4 {
            continue;
        }
        let q = [a[0] + dx * t, a[1] + dy * t, a[2] + (b[2] - a[2]) * t];
        let d2 = dist2([q[0], q[1]], target_xy);
        if d2 < best_edge_d2 - 1e-12 {
            best_edge_d2 = d2;
            best_edge = ClosedEntry { edge: i, t, pt: q };
        }
    }
    if best_edge_d2.sqrt() + 0.05 < best_v_dist {
        best_edge
    } else {
        best
    }
}

/// Optimal entry on a closed polyline minimizing combined transition distance from `prev_xy`
/// and to `next_xy`, while also favoring stay-down link proximity to `prev_xy`.
fn best_closed_entry_between(
    pts: &[[f64; 3]],
    prev_xy: [f64; 2],
    next_xy: Option<[f64; 2]>,
    link_step: f64,
) -> ClosedEntry {
    let Some(next) = next_xy else {
        return best_closed_entry(pts, prev_xy);
    };
    let n = pts.len().saturating_sub(1);
    let score = |p: [f64; 3]| -> f64 {
        let d_in = dist2(prev_xy, [p[0], p[1]]).sqrt();
        let d_out = dist2([p[0], p[1]], next).sqrt();
        // A stay-down link saves a full retract+approach+plunge cycle (equivalent to ~25 mm rapid).
        let link_bonus = if d_in <= link_step { -25.0 } else { 0.0 };
        d_in + d_out + link_bonus
    };
    let mut best = ClosedEntry { edge: 0, t: 0.0, pt: pts[0] };
    let mut best_score = score(pts[0]);
    for i in 1..n {
        let s = score(pts[i]);
        if s < best_score - 1e-9 {
            best_score = s;
            best = ClosedEntry { edge: i, t: 0.0, pt: pts[i] };
        }
    }
    // Also evaluate direct projections of prev, next, and midpoint onto edges.
    for target in [prev_xy, next, [(prev_xy[0] + next[0]) * 0.5, (prev_xy[1] + next[1]) * 0.5]] {
        let cand = best_closed_entry(pts, target);
        let s = score(cand.pt);
        if s < best_score - 0.05 {
            best_score = s;
            best = cand;
        }
    }
    best
}

/// Machine-motion cost model backed by the exact `motion` physics (`cap_speed`, `Motion`, `retime`).
#[derive(Clone, Copy)]
pub(super) struct MotionCost {
    rapid: f64,
    tsc: f64,
    rates: Rates,
    motion: Option<Motion>,
    feed: f64,
    plunge: f64,
    z0: f64,
    sz: f64,
    pass_depth: f64,
}

impl MotionCost {
    pub(super) fn new(machine: &Machine, tool: &Tool, z0: f64, sz: f64, pass_depth: f64) -> Self {
        Self {
            rapid: machine.rapid.max(1.0),
            tsc: machine.tsc,
            rates: machine.rates(),
            motion: machine.motion(),
            feed: tool.feed.max(1e-6),
            plunge: tool.plunge.max(1e-6),
            z0,
            sz,
            pass_depth: pass_depth.max(1e-6),
        }
    }

    /// Time in minutes for one isolated rest-to-rest move from `a` to `b`.
    pub(super) fn single_move_min(&self, a: [f64; 3], b: [f64; 3], rapid: bool, feed: f64) -> f64 {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let dz = b[2] - a[2];
        let len = (dx * dx + dy * dy + dz * dz).sqrt();
        if len <= 1e-9 {
            return 0.0;
        }
        let asked = if rapid { self.rapid } else { feed };
        let speed = cap_speed(&self.rates, asked, a, b).max(1e-6);
        if let Some(m) = self.motion {
            let u = [dx / len, dy / len, dz / len];
            let acc = m.along(u).max(1e-6);
            let vmax = speed / 60.0;
            let peak = vmax.min((acc * len).sqrt());
            let ramp_len = peak * peak / acc;
            let cruise = (len - ramp_len).max(0.0);
            let secs = 2.0 * peak / acc + if peak > 0.0 { cruise / peak } else { 0.0 };
            secs / 60.0 * self.tsc
        } else {
            len / speed * self.tsc
        }
    }

    /// Exact transition time (minutes) from `cur` to the start of the next path using
    /// the current validated stay-down link rule or full safe-Z retract/rapid/approach/plunge.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn transition_min(
        &self,
        cur: [f64; 3],
        entry_xy: [f64; 2],
        first_entry_z: f64,
        allow_link: bool,
        link_step_sq: f64,
        boundary: &Boundary,
        geo: &ToolGeo,
    ) -> f64 {
        let here = [cur[0], cur[1]];
        let mut pos = cur;
        let mut t = 0.0;
        if here != entry_xy {
            // Never link horizontally deeper than one pass_depth below stock surface without
            // a global stock proof, guaranteeing stepdown safety across adjacent paths.
            let link_z = pos[2].max(first_entry_z).max(self.z0 - self.pass_depth);
            let radius = geo.r_at(self.z0 - link_z);
            if allow_link
                && link_z < self.z0
                && dist2(here, entry_xy) <= link_step_sq
                && boundary.permits_flat(here, entry_xy, radius)
            {
                if pos[2] < link_z {
                    let next = [pos[0], pos[1], link_z];
                    t += self.single_move_min(pos, next, false, self.plunge);
                    pos = next;
                }
                let next = [entry_xy[0], entry_xy[1], pos[2]];
                t += self.single_move_min(pos, next, false, self.feed);
                pos = next;
            } else {
                let up = [pos[0], pos[1], self.sz];
                t += self.single_move_min(pos, up, true, 0.0);
                let over = [entry_xy[0], entry_xy[1], self.sz];
                t += self.single_move_min(up, over, true, 0.0);
                pos = over;
            }
        }
        if pos[2] > self.z0 + 0.5 {
            let near = [pos[0], pos[1], self.z0 + 0.5];
            t += self.single_move_min(pos, near, true, 0.0);
            pos = near;
        }
        if pos[2] != first_entry_z {
            let down = [pos[0], pos[1], first_entry_z];
            t += self.single_move_min(pos, down, false, self.plunge);
        }
        t
    }
}

/// Evaluates the complete machine time (minutes) of an `OpPath` item slice using the exact
/// same `cap_speed` and `motion::retime` physics as `Em` + `toolpath::generate`.
pub(super) fn estimate_items_time(items: &[Item], start: [f64; 3], machine: &Machine) -> f64 {
    let rapid = machine.rapid.max(1.0);
    let rates = machine.rates();
    let tsc = machine.tsc;
    let mut cur = start;
    let mut moves = Vec::with_capacity(items.len());
    let mut halted = false;
    let mut plain_time = 0.0;
    for item in items {
        match item {
            Item::Move(seg) => {
                let to = [
                    seg.x().unwrap_or(cur[0]),
                    seg.y().unwrap_or(cur[1]),
                    seg.z().unwrap_or(cur[2]),
                ];
                let len = ((to[0] - cur[0]).powi(2) + (to[1] - cur[1]).powi(2) + (to[2] - cur[2]).powi(2)).sqrt();
                if len > 1e-12 {
                    let asked = if seg.rapid { rapid } else { seg.feed.max(1e-6) };
                    let feed = cap_speed(&rates, asked, cur, to);
                    let dt = len / feed * tsc;
                    plain_time += dt;
                    moves.push(Move {
                        from: cur,
                        to,
                        cut: !seg.rapid,
                        dt,
                        feed,
                        stop: halted,
                        pass: seg.pass as usize,
                        op: 0,
                        alt: false,
                        det: false,
                        lap: seg.lap,
                    });
                    halted = false;
                }
                cur = to;
            }
            Item::Tool { .. } | Item::Stop { .. } | Item::Dwell { .. } => {
                halted = true;
            }
            Item::Comment { .. } => {}
        }
    }
    if let Some(m) = machine.motion() {
        retime(&mut moves, &m, tsc)
    } else {
        plain_time
    }
}

/// A scheduled visit to one `VPath` with its chosen orientation or closed-loop entry.
#[derive(Clone, Copy, Debug)]
struct ScheduledPath {
    index: usize,
    reversed: bool,
    closed_entry: Option<ClosedEntry>,
}

/// Compute actual entry and exit 3D stock coordinates (and first-pass entry Z) for a `VPath`
/// under multi-pass alternating traversal (accounting for even/odd pass parity).
pub(super) fn path_endpoints(
    vp: &VPath,
    reversed: bool,
    closed_entry: Option<ClosedEntry>,
    z0: f64,
    pass_depth: f64,
) -> ([f64; 3], f64, [f64; 3]) {
    let depth = vp.max_depth();
    let passes = vp.passes(pass_depth);
    let first_limit = -depth / passes as f64;
    if vp.is_closed() {
        let p = closed_entry.map_or(vp.points[0], |e| e.pt);
        let entry_z = z0 + p[2].max(first_limit);
        let exit_z = z0 + p[2];
        ([p[0], p[1], entry_z], entry_z, [p[0], p[1], exit_z])
    } else {
        let first = if reversed { *vp.points.last().unwrap() } else { vp.points[0] };
        let other = if reversed { vp.points[0] } else { *vp.points.last().unwrap() };
        let entry_z = z0 + first[2].max(first_limit);
        // Pass 1: first -> other. Pass 2: other -> first. Odd passes exit at `other`, even at `first`.
        let exit_pt = if passes % 2 == 1 { other } else { first };
        let exit_z = z0 + exit_pt[2];
        ([first[0], first[1], entry_z], entry_z, [exit_pt[0], exit_pt[1], exit_z])
    }
}

/// Emit a scheduled list of multi-pass `VPath`s stepping each path down locally in place
/// (used for `FloorInterior` residual floor patches so disconnected patches are visited once).
#[allow(clippy::too_many_arguments)]
fn emit_scheduled_multipass(
    b: &mut PathBuilder,
    paths: &[VPath],
    schedule: &[ScheduledPath],
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    z0: f64,
    sz: f64,
    pass_depth: f64,
    link_step: f64,
    pass_counter: &mut u32,
    allow_link_first: bool,
    cancel: &Cancel,
) -> Result<(), GenError> {
    let link_step_sq = link_step * link_step;
    for (idx, item) in schedule.iter().enumerate() {
        if idx.is_multiple_of(128) && cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        let vp = &paths[item.index];
        let rotated;
        let points: &[[f64; 3]] = if let Some(ce) = item.closed_entry {
            rotated = rotate_closed(&vp.points, ce);
            &rotated
        } else {
            &vp.points
        };
        let is_closed = points.len() >= 2 && points.first() == points.last();
        let depth = vp.max_depth();
        let passes = vp.passes(pass_depth);
        let start_pt = if !is_closed && item.reversed { *points.last().unwrap() } else { points[0] };
        let [x, y, start_z] = start_pt;
        *pass_counter += 1;
        b.pn = *pass_counter;
        let here = [b.cur[0], b.cur[1]];
        let entry = [x, y];
        if here != entry {
            let first_z = z0 + start_z.max(-depth / passes as f64);
            let link_z = b.cur[2].max(first_z).max(z0 - pass_depth);
            let radius = geo.r_at(z0 - link_z);
            if (idx > 0 || allow_link_first)
                && link_z < z0
                && dist2(here, entry) <= link_step_sq
                && boundary.permits_flat(here, entry, radius)
            {
                if b.cur[2] < link_z {
                    b.feed(None, None, Some(link_z), tool.plunge, MoveKind::Link);
                }
                b.feed(Some(x), Some(y), None, tool.feed, MoveKind::Link);
            } else {
                b.rapid(None, None, Some(sz), MoveKind::Retract);
                b.rapid(Some(x), Some(y), None, MoveKind::Approach);
            }
        }
        if b.cur[2] > z0 + 0.5 {
            b.rapid(None, None, Some(z0 + 0.5), MoveKind::Approach);
        }
        for pass in 1..=passes {
            let limit = -depth * pass as f64 / passes as f64;
            let pass_rev = if is_closed {
                false
            } else {
                item.reversed ^ pass.is_multiple_of(2)
            };
            let at = |i| points[if pass_rev { points.len() - 1 - i } else { i }];
            let entry_z = z0 + at(0)[2].max(limit);
            if b.cur[2] != entry_z {
                b.feed(None, None, Some(entry_z), tool.plunge, MoveKind::Plunge);
            }
            for i in 1..points.len() {
                let [px, py, pz] = at(i);
                let z = z0 + pz.max(limit);
                let dz = b.cur[2] - z;
                let len = (px - b.cur[0]).hypot(py - b.cur[1]).hypot(dz);
                let feed = if dz > 0.0 {
                    tool.feed.min(tool.plunge * len / dz)
                } else {
                    tool.feed
                };
                b.feed(Some(px), Some(py), Some(z), feed, MoveKind::Cut);
            }
        }
    }
    Ok(())
}

/// Deterministic 2D spatial grid indexing candidate entry points of paths for O(1) neighbor
/// lookup when `N` is large (including `N > 2,000`).
struct SpatialGrid {
    cell: f64,
    buckets: BTreeMap<(i32, i32), Vec<usize>>,
    min_cell: (i32, i32),
    max_cell: (i32, i32),
}

impl SpatialGrid {
    fn build(paths: &[VPath]) -> Self {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for vp in paths {
            for pt in [vp.points[0], *vp.points.last().unwrap()] {
                lo[0] = lo[0].min(pt[0]);
                lo[1] = lo[1].min(pt[1]);
                hi[0] = hi[0].max(pt[0]);
                hi[1] = hi[1].max(pt[1]);
            }
        }
        let area = ((hi[0] - lo[0]).max(1.0) * (hi[1] - lo[1]).max(1.0)).max(1.0);
        let cell = (area / (paths.len() as f64).max(1.0)).sqrt().clamp(2.0, 50.0);
        let key_of = |p: [f64; 2]| ((p[0] / cell).floor() as i32, (p[1] / cell).floor() as i32);
        let mut buckets: BTreeMap<(i32, i32), Vec<usize>> = BTreeMap::new();
        let mut min_cell = (i32::MAX, i32::MAX);
        let mut max_cell = (i32::MIN, i32::MIN);
        let mut insert = |c: (i32, i32), idx: usize| {
            min_cell.0 = min_cell.0.min(c.0);
            min_cell.1 = min_cell.1.min(c.1);
            max_cell.0 = max_cell.0.max(c.0);
            max_cell.1 = max_cell.1.max(c.1);
            let list = buckets.entry(c).or_default();
            if list.last() != Some(&idx) {
                list.push(idx);
            }
        };
        for (idx, vp) in paths.iter().enumerate() {
            let c0 = key_of([vp.points[0][0], vp.points[0][1]]);
            insert(c0, idx);
            let last = *vp.points.last().unwrap();
            let c1 = key_of([last[0], last[1]]);
            if c1 != c0 {
                insert(c1, idx);
            }
            // For closed paths with large spans, also index midpoint vertex.
            if vp.is_closed() && vp.points.len() > 3 {
                let mid = vp.points[vp.points.len() / 2];
                let cm = key_of([mid[0], mid[1]]);
                if cm != c0 && cm != c1 {
                    insert(cm, idx);
                }
            }
        }
        Self { cell, buckets, min_cell, max_cell }
    }

    /// Deterministically collect up to `target` unvisited candidate path indices around `xy`.
    fn query_unvisited(&self, xy: [f64; 2], visited: &[bool], target: usize, out: &mut Vec<usize>) {
        out.clear();
        let cx = (xy[0] / self.cell).floor() as i32;
        let cy = (xy[1] / self.cell).floor() as i32;
        let max_r = (cx - self.min_cell.0)
            .abs()
            .max((self.max_cell.0 - cx).abs())
            .max((cy - self.min_cell.1).abs())
            .max((self.max_cell.1 - cy).abs())
            .min(64);
        for r in 0..=max_r {
            if r == 0 {
                if let Some(ids) = self.buckets.get(&(cx, cy)) {
                    for &id in ids {
                        if !visited[id] && !out.contains(&id) {
                            out.push(id);
                        }
                    }
                }
            } else {
                for dx in -r..=r {
                    for &(x, y) in &[(cx + dx, cy - r), (cx + dx, cy + r)] {
                        if let Some(ids) = self.buckets.get(&(x, y)) {
                            for &id in ids {
                                if !visited[id] && !out.contains(&id) {
                                    out.push(id);
                                }
                            }
                        }
                    }
                }
                for dy in (-r + 1)..=(r - 1) {
                    for &(x, y) in &[(cx - r, cy + dy), (cx + r, cy + dy)] {
                        if let Some(ids) = self.buckets.get(&(x, y)) {
                            for &id in ids {
                                if !visited[id] && !out.contains(&id) {
                                    out.push(id);
                                }
                            }
                        }
                    }
                }
            }
            // Stop once we have enough candidates AND have checked at least one ring beyond the first hit.
            if out.len() >= target {
                break;
            }
        }
        out.sort_unstable();
    }
}

/// Endpoint-aware greedy + bounded local improvement scheduler for `VPath`s.
#[allow(clippy::too_many_arguments)]
fn build_optimized_schedule(
    paths: &[VPath],
    start: [f64; 3],
    cost: &MotionCost,
    boundary: &Boundary,
    geo: &ToolGeo,
    z0: f64,
    pass_depth: f64,
    link_step: f64,
    allow_link_first: bool,
    cancel: &Cancel,
) -> Result<Vec<ScheduledPath>, GenError> {
    let n = paths.len();
    if n == 0 {
        return Ok(Vec::new());
    }
    let link_step_sq = link_step * link_step;
    let use_grid = n > 512;
    let grid = use_grid.then(|| SpatialGrid::build(paths));
    let mut visited = vec![false; n];
    let mut schedule = Vec::with_capacity(n);
    let mut cur = start;
    let mut cands = Vec::with_capacity(64);
    let mut first_unvisited = 0usize;

    for step in 0..n {
        if step.is_multiple_of(64) && cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        while first_unvisited < n && visited[first_unvisited] {
            first_unvisited += 1;
        }
        let allow_link = step > 0 || allow_link_first;
        let candidates: &[usize] = if let Some(ref g) = grid {
            if n - step <= 128 {
                cands.clear();
                for (i, &v) in visited.iter().enumerate().skip(first_unvisited) {
                    if !v {
                        cands.push(i);
                    }
                }
            } else {
                g.query_unvisited([cur[0], cur[1]], &visited, 48, &mut cands);
                if cands.is_empty() {
                    cands.push(first_unvisited);
                }
            }
            &cands
        } else {
            cands.clear();
            for (i, &v) in visited.iter().enumerate().skip(first_unvisited) {
                if !v {
                    cands.push(i);
                }
            }
            &cands
        };

        let mut best: Option<(f64, ScheduledPath, [f64; 3])> = None;
        for &i in candidates {
            let vp = &paths[i];
            if vp.is_closed() {
                let ce = best_closed_entry(&vp.points, [cur[0], cur[1]]);
                let (entry, first_z, exit) = path_endpoints(vp, false, Some(ce), z0, pass_depth);
                let t = cost.transition_min(cur, [entry[0], entry[1]], first_z, allow_link, link_step_sq, boundary, geo);
                let better = match best {
                    None => true,
                    Some((bt, bp, _)) => t < bt - 1e-12 || ((t - bt).abs() <= 1e-12 && i < bp.index),
                };
                if better {
                    best = Some((t, ScheduledPath { index: i, reversed: false, closed_entry: Some(ce) }, exit));
                }
            } else {
                let orientations: &[bool] = if vp.reversible { &[false, true] } else { &[false] };
                for &rev in orientations {
                    let (entry, first_z, exit) = path_endpoints(vp, rev, None, z0, pass_depth);
                    let t = cost.transition_min(cur, [entry[0], entry[1]], first_z, allow_link, link_step_sq, boundary, geo);
                    let better = match best {
                        None => true,
                        Some((bt, bp, _)) => {
                            t < bt - 1e-12
                                || ((t - bt).abs() <= 1e-12 && (i, rev) < (bp.index, bp.reversed))
                        }
                    };
                    if better {
                        best = Some((t, ScheduledPath { index: i, reversed: rev, closed_entry: None }, exit));
                    }
                }
            }
        }
        let (_, chosen, exit) = best.unwrap();
        visited[chosen.index] = true;
        schedule.push(chosen);
        cur = exit;
    }

    // Bounded local improvement for interactive-sized path counts (orientation flips, 2-opt,
    // and pair-aware closed-loop entry re-rotation), scoring only the affected local slice.
    if (2..=600).contains(&n) {
        // Compute exit position after each scheduled step (index 0..n) to allow O(1) local deltas.
        let mut exits = vec![start; n];
        let recompute_exits = |seq: &[ScheduledPath], exits: &mut [[f64; 3]]| {
            for (k, sp) in seq.iter().enumerate() {
                let (_, _, ex) = path_endpoints(&paths[sp.index], sp.reversed, sp.closed_entry, z0, pass_depth);
                exits[k] = ex;
            }
        };
        recompute_exits(&schedule, &mut exits);

        let trans_cost = |prev: [f64; 3], sp: ScheduledPath, allow_link: bool| -> f64 {
            let vp = &paths[sp.index];
            let (entry, first_z, _) = path_endpoints(vp, sp.reversed, sp.closed_entry, z0, pass_depth);
            cost.transition_min(prev, [entry[0], entry[1]], first_z, allow_link, link_step_sq, boundary, geo)
        };

        let slice_cost = |prev: [f64; 3], slice: &[ScheduledPath], first_idx: usize, next_sp: Option<ScheduledPath>| -> f64 {
            let mut pos = prev;
            let mut total = 0.0;
            for (off, sp) in slice.iter().enumerate() {
                let vp = &paths[sp.index];
                let (entry, first_z, exit) = path_endpoints(vp, sp.reversed, sp.closed_entry, z0, pass_depth);
                total += cost.transition_min(pos, [entry[0], entry[1]], first_z, first_idx + off > 0 || allow_link_first, link_step_sq, boundary, geo);
                pos = exit;
            }
            if let Some(nsp) = next_sp {
                total += trans_cost(pos, nsp, true);
            }
            total
        };

        // 1. Single-path orientation flip pass (O(n) total).
        for _pass in 0..2 {
            if cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let mut improved = false;
            for i in 0..n {
                if !paths[schedule[i].index].reversible {
                    continue;
                }
                let prev = if i == 0 { start } else { exits[i - 1] };
                let next_sp = schedule.get(i + 1).copied();
                let old_t = slice_cost(prev, &schedule[i..=i], i, next_sp);
                schedule[i].reversed = !schedule[i].reversed;
                let new_t = slice_cost(prev, &schedule[i..=i], i, next_sp);
                if new_t + 1e-9 < old_t {
                    let (_, _, ex) = path_endpoints(&paths[schedule[i].index], schedule[i].reversed, schedule[i].closed_entry, z0, pass_depth);
                    exits[i] = ex;
                    improved = true;
                } else {
                    schedule[i].reversed = !schedule[i].reversed;
                }
            }
            if !improved {
                break;
            }
        }

        // 2. Bounded 2-opt segment reversal with parity-aware open reversal (O(n * window^2)).
        let window = 24usize;
        let mut scratch = Vec::with_capacity(window + 1);
        for _sweep in 0..2 {
            if cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let mut improved = false;
            let mut i = 0;
            while i + 1 < n {
                if i.is_multiple_of(32) && cancel.is_cancelled() {
                    return Err(GenError::Cancelled);
                }
                let prev = if i == 0 { start } else { exits[i - 1] };
                let j_max = (i + window).min(n - 1);
                let mut best_j: Option<(usize, f64)> = None;
                for j in (i + 1)..=j_max {
                    let next_sp = schedule.get(j + 1).copied();
                    let cur_t = slice_cost(prev, &schedule[i..=j], i, next_sp);
                    scratch.clear();
                    scratch.extend(schedule[i..=j].iter().rev().copied());
                    for sp in &mut scratch {
                        let vp = &paths[sp.index];
                        if vp.reversible && vp.passes(pass_depth) % 2 == 1 {
                            sp.reversed = !sp.reversed;
                        }
                    }
                    let new_t = slice_cost(prev, &scratch, i, next_sp);
                    let gain = cur_t - new_t;
                    if gain > 1e-7 && best_j.is_none_or(|(_, bg)| gain > bg) {
                        best_j = Some((j, gain));
                    }
                }
                if let Some((j, _)) = best_j {
                    schedule[i..=j].reverse();
                    for sp in &mut schedule[i..=j] {
                        let vp = &paths[sp.index];
                        if vp.reversible && vp.passes(pass_depth) % 2 == 1 {
                            sp.reversed = !sp.reversed;
                        }
                    }
                    recompute_exits(&schedule, &mut exits);
                    improved = true;
                    i = j + 1;
                } else {
                    i += 1;
                }
            }
            if !improved {
                break;
            }
        }

        // 3. Re-rotate closed loops accounting for both predecessor exit and successor entry (O(n) total).
        for i in 0..n {
            if i.is_multiple_of(64) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let sp = schedule[i];
            let vp = &paths[sp.index];
            if vp.is_closed() {
                let prev = if i == 0 { start } else { exits[i - 1] };
                let next_sp = schedule.get(i + 1).copied();
                let next_xy = next_sp.map(|nsp| {
                    let nvp = &paths[nsp.index];
                    let (ne, _, _) = path_endpoints(nvp, nsp.reversed, nsp.closed_entry, z0, pass_depth);
                    [ne[0], ne[1]]
                });
                let old_t = slice_cost(prev, &schedule[i..=i], i, next_sp);
                let cand_ce = best_closed_entry_between(&vp.points, [prev[0], prev[1]], next_xy, link_step);
                let old_ce = schedule[i].closed_entry;
                schedule[i].closed_entry = Some(cand_ce);
                let new_t = slice_cost(prev, &schedule[i..=i], i, next_sp);
                if new_t + 1e-9 < old_t {
                    let (_, _, ex) = path_endpoints(vp, false, Some(cand_ce), z0, pass_depth);
                    exits[i] = ex;
                } else {
                    schedule[i].closed_entry = old_ce;
                }
            }
        }
    }

    Ok(schedule)
}

/// Legacy Phase 0 schedule (`nearest_order` by start point for <= 2,000 paths, identity above)
/// used as the safe non-regression comparison baseline.
fn build_baseline_schedule(paths: &[VPath], start: [f64; 3]) -> Vec<ScheduledPath> {
    let order = if paths.len() <= 2000 {
        let starts: Vec<_> = paths.iter().map(|p| [p.points[0][0], p.points[0][1]]).collect();
        nearest_order(&starts, [start[0], start[1]])
    } else {
        (0..paths.len()).collect()
    };
    order
        .into_iter()
        .map(|index| ScheduledPath { index, reversed: false, closed_entry: None })
        .collect()
}

/// Emit a scheduled list of single-pass `VPath`s within one Phase 2 machining stage
/// (one rough level, `FloorFinish`, or `VFinish`).
#[allow(clippy::too_many_arguments)]
fn emit_scheduled_single_pass(
    b: &mut PathBuilder,
    paths: &[VPath],
    schedule: &[ScheduledPath],
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    z0: f64,
    sz: f64,
    pass_depth: f64,
    link_step: f64,
    pass_counter: &mut u32,
    allow_link_first: bool,
    cancel: &Cancel,
) -> Result<(), GenError> {
    let link_step_sq = link_step * link_step;
    for (idx, item) in schedule.iter().enumerate() {
        if idx.is_multiple_of(128) && cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        let vp = &paths[item.index];
        let rotated;
        let points: &[[f64; 3]] = if let Some(ce) = item.closed_entry {
            rotated = rotate_closed(&vp.points, ce);
            &rotated
        } else {
            &vp.points
        };
        let is_closed = points.len() >= 2 && points.first() == points.last();
        let rev = !is_closed && item.reversed;
        let at = |i: usize| points[if rev { points.len() - 1 - i } else { i }];
        let [x, y, start_z] = at(0);
        let entry_z = z0 + start_z;
        *pass_counter += 1;
        b.pn = *pass_counter;

        let here = [b.cur[0], b.cur[1]];
        let entry = [x, y];
        if here != entry {
            let link_z = b.cur[2].max(entry_z).max(z0 - pass_depth);
            let radius = geo.r_at(z0 - link_z);
            if (idx > 0 || allow_link_first)
                && link_z < z0
                && dist2(here, entry) <= link_step_sq
                && boundary.permits_flat(here, entry, radius)
            {
                if b.cur[2] < link_z {
                    b.feed(None, None, Some(link_z), tool.plunge, MoveKind::Link);
                }
                b.feed(Some(x), Some(y), None, tool.feed, MoveKind::Link);
            } else {
                b.rapid(None, None, Some(sz), MoveKind::Retract);
                b.rapid(Some(x), Some(y), None, MoveKind::Approach);
            }
        }
        if b.cur[2] > z0 + 0.5 {
            b.rapid(None, None, Some(z0 + 0.5), MoveKind::Approach);
        }
        if b.cur[2] > entry_z {
            // Step vertical re-entry through already-cleared depth in <= pass_depth increments
            // so every individual vertical plunge move obeys `from[2].min(z0) - to[2] <= pass_depth`.
            let mut z_top = b.cur[2].min(z0);
            while z_top - entry_z > pass_depth + 1e-6 {
                let next_z = (z_top - pass_depth).max(entry_z);
                b.feed(None, None, Some(next_z), tool.plunge, MoveKind::Plunge);
                z_top = next_z;
            }
            if b.cur[2] != entry_z {
                b.feed(None, None, Some(entry_z), tool.plunge, MoveKind::Plunge);
            }
        } else if b.cur[2] < entry_z {
            b.feed(None, None, Some(entry_z), tool.plunge, MoveKind::Plunge);
        }

        for i in 1..points.len() {
            let [px, py, pz] = at(i);
            let z = z0 + pz;
            let dz = b.cur[2] - z;
            let len = (px - b.cur[0]).hypot(py - b.cur[1]).hypot(dz);
            let feed = if dz > 0.0 {
                tool.feed.min(tool.plunge * len / dz)
            } else {
                tool.feed
            };
            b.feed(Some(px), Some(py), Some(z), feed, MoveKind::Cut);
        }
    }
    Ok(())
}

/// Plans and emits one single-pass V-carve stage (`VRough` level, `FloorFinish`, or `VFinish`),
/// comparing endpoint-aware scheduling against the stage's start-point baseline with the exact
/// machine-time model and retaining the cheaper equally-safe candidate.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_stage_paths(
    b: &mut PathBuilder,
    paths: &[VPath],
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    machine: &Machine,
    z0: f64,
    sz: f64,
    pass_depth: f64,
    link_step: f64,
    pass_counter: &mut u32,
    allow_link_first: bool,
    cancel: &Cancel,
) -> Result<(), GenError> {
    if paths.is_empty() {
        return Ok(());
    }
    if cancel.is_cancelled() {
        return Err(GenError::Cancelled);
    }
    let start = b.cur;
    let cost = MotionCost::new(machine, tool, z0, sz, pass_depth);

    // Every path in a Phase 2 stage is a single-pass task, so parity_pd = INFINITY gives exact
    // single-pass entry/exit while `cost.pass_depth` enforces the safe stay-down link depth cap.
    let opt_sched = build_optimized_schedule(
        paths, start, &cost, boundary, geo, z0, f64::INFINITY, link_step, allow_link_first, cancel,
    )?;
    let mut opt_counter = *pass_counter;
    let mut opt_b = PathBuilder::new(b.oi, start);
    emit_scheduled_single_pass(
        &mut opt_b, paths, &opt_sched, boundary, geo, tool, z0, sz, pass_depth, link_step,
        &mut opt_counter, allow_link_first, cancel,
    )?;
    let opt_time = estimate_items_time(&opt_b.items, start, machine);

    let base_sched = build_baseline_schedule(paths, start);
    let mut base_counter = *pass_counter;
    let mut base_b = PathBuilder::new(b.oi, start);
    emit_scheduled_single_pass(
        &mut base_b, paths, &base_sched, boundary, geo, tool, z0, sz, pass_depth, link_step,
        &mut base_counter, allow_link_first, cancel,
    )?;
    let base_time = estimate_items_time(&base_b.items, start, machine);

    let (chosen, chosen_counter) = if opt_time + 1e-9 < base_time {
        (opt_b, opt_counter)
    } else {
        (base_b, base_counter)
    };
    b.items.extend(chosen.items);
    b.cur = chosen.cur;
    b.pn = chosen.pn;
    *pass_counter = chosen_counter;
    Ok(())
}

/// Plans and emits a multi-pass-in-place stage (`FloorFinish` residual floor rings) before `VFinish`,
/// stepping each ring down locally in `<= pass_depth` increments so disconnected residual patches
/// are visited once without repeated cross-panel rapids.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_multipass_stage_paths(
    b: &mut PathBuilder,
    paths: &[VPath],
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    machine: &Machine,
    z0: f64,
    sz: f64,
    pass_depth: f64,
    link_step: f64,
    pass_counter: &mut u32,
    allow_link_first: bool,
    cancel: &Cancel,
) -> Result<(), GenError> {
    if paths.is_empty() {
        return Ok(());
    }
    if cancel.is_cancelled() {
        return Err(GenError::Cancelled);
    }
    let start = b.cur;
    let cost = MotionCost::new(machine, tool, z0, sz, pass_depth);

    let opt_sched = build_optimized_schedule(
        paths, start, &cost, boundary, geo, z0, pass_depth, link_step, allow_link_first, cancel,
    )?;
    let mut opt_counter = *pass_counter;
    let mut opt_b = PathBuilder::new(b.oi, start);
    emit_scheduled_multipass(
        &mut opt_b, paths, &opt_sched, boundary, geo, tool, z0, sz, pass_depth, link_step,
        &mut opt_counter, allow_link_first, cancel,
    )?;
    let opt_time = estimate_items_time(&opt_b.items, start, machine);

    let base_sched = build_baseline_schedule(paths, start);
    let mut base_counter = *pass_counter;
    let mut base_b = PathBuilder::new(b.oi, start);
    emit_scheduled_multipass(
        &mut base_b, paths, &base_sched, boundary, geo, tool, z0, sz, pass_depth, link_step,
        &mut base_counter, allow_link_first, cancel,
    )?;
    let base_time = estimate_items_time(&base_b.items, start, machine);

    let (chosen, chosen_counter) = if opt_time + 1e-9 < base_time {
        (opt_b, opt_counter)
    } else {
        (base_b, base_counter)
    };
    b.items.extend(chosen.items);
    b.cur = chosen.cur;
    b.pn = chosen.pn;
    *pass_counter = chosen_counter;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::ToolGeo;

    fn test_machine() -> Machine {
        Machine {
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
        }
    }

    fn test_vbit() -> (Tool, ToolGeo) {
        let t = Tool {
            id: "v90".into(),
            name: "90 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 12.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 2.0,
            notes: String::new(),
            tip: 0.0,
            arc: 0.0,
            concave: false,
            flute: 0.0,
            shank: 0.0,
            stick: 0.0,
            color: None,
            number: None,
            length_offset: None,
        };
        let g = ToolGeo::new(&t);
        (t, g)
    }

    #[test]
    fn endpoint_parity_fixes_start_based_nearest_order_mistake() {
        let paths = vec![
            VPath::new(vec![[0.0, 0.0, -1.5], [100.0, 0.0, -1.5]], true),
            VPath::new(vec![[5.0, 0.0, -1.5], [15.0, 0.0, -1.5]], true),
            VPath::new(vec![[102.0, 0.0, -1.5], [112.0, 0.0, -1.5]], true),
        ];
        let (tool, geo) = test_vbit();
        let machine = test_machine();
        let boundary = Boundary::new(&[]);
        let cost = MotionCost::new(&machine, &tool, 0.0, 5.0, 2.0);
        let cancel = Cancel::never();

        let opt = build_optimized_schedule(&paths, [0.0, 0.0, 5.0], &cost, &boundary, &geo, 0.0, 2.0, 0.45, false, &cancel).unwrap();
        let base = build_baseline_schedule(&paths, [0.0, 0.0, 5.0]);
        assert_eq!(base.iter().map(|s| s.index).collect::<Vec<_>>(), vec![0, 1, 2], "old start-based order makes the mistake");

        let mut opt_b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        let mut c1 = 0;
        emit_scheduled_multipass(&mut opt_b, &paths, &opt, &boundary, &geo, &tool, 0.0, 5.0, 2.0, 0.45, &mut c1, false, &cancel).unwrap();
        let mut base_b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        let mut c2 = 0;
        emit_scheduled_multipass(&mut base_b, &paths, &base, &boundary, &geo, &tool, 0.0, 5.0, 2.0, 0.45, &mut c2, false, &cancel).unwrap();

        let t_opt = estimate_items_time(&opt_b.items, [0.0, 0.0, 5.0], &machine);
        let t_base = estimate_items_time(&base_b.items, [0.0, 0.0, 5.0], &machine);
        assert!(t_opt < t_base * 0.90, "endpoint-aware time {t_opt:.4} should clearly beat baseline {t_base:.4}");
    }

    #[test]
    fn even_and_odd_pass_counts_compute_exact_exits() {
        let vp = VPath::new(vec![[10.0, 0.0, -1.0], [90.0, 0.0, -3.5]], true);
        let (e_f, _, x_f) = path_endpoints(&vp, false, None, 0.0, 2.0);
        assert_eq!([e_f[0], x_f[0]], [10.0, 10.0]);
        let (e_r, _, x_r) = path_endpoints(&vp, true, None, 0.0, 2.0);
        assert_eq!([e_r[0], x_r[0]], [90.0, 90.0]);

        let (e_f3, _, x_f3) = path_endpoints(&vp, false, None, 0.0, 1.2);
        assert_eq!([e_f3[0], x_f3[0]], [10.0, 90.0]);
        let (e_r3, _, x_r3) = path_endpoints(&vp, true, None, 0.0, 1.2);
        assert_eq!([e_r3[0], x_r3[0]], [90.0, 10.0]);
    }

    #[test]
    fn closed_loop_rotation_preserves_winding_and_closure() {
        let sq = vec![
            [0.0, 0.0, -2.0],
            [40.0, 0.0, -2.0],
            [40.0, 40.0, -2.0],
            [0.0, 40.0, -2.0],
            [0.0, 0.0, -2.0],
        ];
        let signed_area = |pts: &[[f64; 3]]| -> f64 {
            pts.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>() * 0.5
        };
        let ce = best_closed_entry(&sq, [45.0, 20.0]);
        let rot = rotate_closed(&sq, ce);
        assert_eq!(rot.first(), rot.last(), "must remain closed");
        assert!((rot[0][0] - 40.0).abs() < 1e-6 && (rot[0][1] - 20.0).abs() < 1e-6);
        assert!((signed_area(&rot) - signed_area(&sq)).abs() < 1e-6, "winding and area must be preserved");
    }

    #[test]
    fn over_2000_paths_are_ordered_deterministically_and_faster_than_unsorted() {
        let mut paths = Vec::with_capacity(2100);
        for i in 0..2100usize {
            let x = ((i * 73) % 50) as f64 * 10.0;
            let y = ((i * 41) % 42) as f64 * 10.0;
            paths.push(VPath::new(vec![[x, y, -1.0], [x + 4.0, y, -1.0]], true));
        }
        let (tool, geo) = test_vbit();
        let machine = test_machine();
        let boundary = Boundary::new(&[]);
        let cost = MotionCost::new(&machine, &tool, 0.0, 5.0, 2.0);
        let cancel = Cancel::never();

        let s1 = build_optimized_schedule(&paths, [0.0, 0.0, 5.0], &cost, &boundary, &geo, 0.0, 2.0, 0.45, false, &cancel).unwrap();
        let s2 = build_optimized_schedule(&paths, [0.0, 0.0, 5.0], &cost, &boundary, &geo, 0.0, 2.0, 0.45, false, &cancel).unwrap();
        assert_eq!(
            s1.iter().map(|s| (s.index, s.reversed)).collect::<Vec<_>>(),
            s2.iter().map(|s| (s.index, s.reversed)).collect::<Vec<_>>(),
            "ordering above 2,000 paths must be deterministic"
        );
        let base = build_baseline_schedule(&paths, [0.0, 0.0, 5.0]);
        let mut opt_b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        let mut c1 = 0;
        emit_scheduled_multipass(&mut opt_b, &paths, &s1, &boundary, &geo, &tool, 0.0, 5.0, 2.0, 0.45, &mut c1, false, &cancel).unwrap();
        let mut base_b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        let mut c2 = 0;
        emit_scheduled_multipass(&mut base_b, &paths, &base, &boundary, &geo, &tool, 0.0, 5.0, 2.0, 0.45, &mut c2, false, &cancel).unwrap();
        let t_opt = estimate_items_time(&opt_b.items, [0.0, 0.0, 5.0], &machine);
        let t_base = estimate_items_time(&base_b.items, [0.0, 0.0, 5.0], &machine);
        assert!(t_opt < t_base * 0.75, "spatial >2000 ordering {t_opt:.3} should greatly beat unsorted {t_base:.3}");
    }
}
