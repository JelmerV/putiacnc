//! Unified validated transition movement representation shared verbatim by
//! validation, machine-time estimation, and emission.
//!
//! Safety guarantees:
//! - Validation, timing, and emission operate on the EXACT same `Vec<TransitionSeg>`.
//!   There is zero possibility of validating a lift-then-traverse while emitting a diagonal XYZ.
//! - `TraversedGraph` is used strictly as a candidate path generator; every materialized
//!   backtrack segment, quantized endpoint hop, entry connector, and exit connector is
//!   independently proven clear against committed `StockEvidence`, `Boundary`, and `ObstacleChecker`.
//! - Every non-full-retract transition requires `obs.obstacles_known`, machine XY/Z limits,
//!   clamp + holder-vs-clamp + holder-vs-stock clearance, and cutter/shank boundary clearance.

use super::evidence::StockEvidence;
use super::obstacles::ObstacleChecker;
use super::traversed::MAX_BACKTRACK_LEN_MM;
use super::{dist2_xy, Z_CLEAR_MARGIN};
use crate::model::Tool;
use crate::toolpath::oppath::MoveKind;
use crate::toolpath::strategy::vcarve::medial::Boundary;
use crate::toolpath::strategy::vcarve::route::{cut_feed, MotionCost, MoveSink};
use crate::toolpath::ToolGeo;

/// One concrete atomic transition move shared identically by validation, timing, and emission.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::toolpath::strategy::vcarve) struct TransitionSeg {
    pub(super) from: [f64; 3],
    pub(super) to: [f64; 3],
    pub(super) rapid: bool,
    pub(super) feed: f64,
    pub(super) kind: MoveKind,
}

/// A concrete, validated sequence of transition moves from `cur` to `[entry[0], entry[1], end[2]]`,
/// ready for the caller to plunge vertically down to `entry[2]`.
#[derive(Clone, Debug)]
pub(in crate::toolpath::strategy::vcarve) struct ValidatedTransition {
    pub(super) segs: Vec<TransitionSeg>,
    pub(super) end: [f64; 3],
}

impl ValidatedTransition {
    fn full_retract(cur: [f64; 3], entry_xy: [f64; 2], sz: f64) -> Self {
        let mut segs = Vec::with_capacity(2);
        let mut pos = cur;
        if (pos[2] - sz).abs() > 1e-9 {
            let lift = [pos[0], pos[1], sz];
            segs.push(TransitionSeg {
                from: pos,
                to: lift,
                rapid: true,
                feed: 0.0,
                kind: MoveKind::Retract,
            });
            pos = lift;
        }
        let to_xy = [entry_xy[0], entry_xy[1], pos[2]];
        if dist2_xy([pos[0], pos[1]], entry_xy) > 1e-12 {
            segs.push(TransitionSeg {
                from: pos,
                to: to_xy,
                rapid: true,
                feed: 0.0,
                kind: MoveKind::Approach,
            });
            pos = to_xy;
        }
        Self { segs, end: pos }
    }

    /// Estimate exact transition time (minutes) over the concrete `segs` plus plunge to `entry[2]`.
    pub(super) fn estimate_min(&self, entry: [f64; 3], cost: &MotionCost) -> f64 {
        let mut t = 0.0;
        for s in &self.segs {
            t += cost.move_min(s.from, s.to, s.rapid, s.feed);
        }
        t += cost.plunge_from_min(self.end, entry[2]);
        t
    }

    /// Emit the exact validated `segs` verbatim to `sink`.
    pub(in crate::toolpath::strategy::vcarve) fn emit<S: MoveSink>(&self, sink: &mut S) {
        for s in &self.segs {
            let cur = sink.cur();
            let dx = (s.to[0] - cur[0]).abs();
            let dy = (s.to[1] - cur[1]).abs();
            let dz = (s.to[2] - cur[2]).abs();
            if dx <= 1e-12 && dy <= 1e-12 && dz <= 1e-12 {
                continue;
            }
            let x = (dx > 1e-12).then_some(s.to[0]);
            let y = (dy > 1e-12).then_some(s.to[1]);
            let z = (dz > 1e-12).then_some(s.to[2]);
            if s.rapid {
                sink.rapid(x, y, z, s.kind);
            } else {
                sink.feed(x, y, z, s.feed, s.kind);
            }
        }
    }
}

/// Push a vertical Z move if `pos[2]` differs from `target_z`.
#[inline]
fn push_z_move(segs: &mut Vec<TransitionSeg>, pos: &mut [f64; 3], target_z: f64, feed: f64) {
    if (pos[2] - target_z).abs() > 1e-9 {
        let to = [pos[0], pos[1], target_z];
        segs.push(TransitionSeg {
            from: *pos,
            to,
            rapid: false,
            feed,
            kind: MoveKind::Link,
        });
        *pos = to;
    }
}

/// Push a horizontal XY move at current Z if `pos` XY differs from `target_xy`.
#[inline]
fn push_xy_move(segs: &mut Vec<TransitionSeg>, pos: &mut [f64; 3], target_xy: [f64; 2], feed: f64) {
    if dist2_xy([pos[0], pos[1]], target_xy) > 1e-12 {
        let to = [target_xy[0], target_xy[1], pos[2]];
        segs.push(TransitionSeg {
            from: *pos,
            to,
            rapid: false,
            feed,
            kind: MoveKind::Link,
        });
        *pos = to;
    }
}

/// Build an explicit lift-then-traverse feed transition at `travel_z`.
/// Always lifts vertically to `travel_z` BEFORE moving in XY; never descends below `cur[2]`
/// during the initial lift (if `cur[2] > travel_z`, stays at `cur[2]` or validates explicit descent).
fn build_lift_traverse(
    cur: [f64; 3],
    entry_xy: [f64; 2],
    travel_z: f64,
    lift_feed: f64,
    xy_feed: f64,
) -> Option<ValidatedTransition> {
    // Never descend into unvalidated stock before traversing; only lift or stay level.
    if travel_z < cur[2] - 1e-9 {
        return None;
    }
    let mut segs = Vec::with_capacity(2);
    let mut pos = cur;
    push_z_move(&mut segs, &mut pos, travel_z, lift_feed);
    push_xy_move(&mut segs, &mut pos, entry_xy, xy_feed);
    Some(ValidatedTransition { segs, end: pos })
}

/// Build an explicit, piecewise lift-then-traverse backtrack candidate from a raw
/// `TraversedGraph` node chain. Every upward Z change is emitted as a dedicated vertical lift
/// BEFORE horizontal traversal so no diagonal move ever cuts into shallower stock.
fn build_backtrack_candidate(
    cur: [f64; 3],
    entry: [f64; 3],
    z0: f64,
    tool: &Tool,
    stock: &StockEvidence,
) -> Option<ValidatedTransition> {
    let chain = stock.traversed.find_candidate_chain([cur[0], cur[1]], [entry[0], entry[1]])?;
    let safe_z = |depth: f64| -> f64 {
        let d = (depth - Z_CLEAR_MARGIN).max(0.0);
        (z0 - d).min(z0 - 0.05)
    };
    let mut segs = Vec::with_capacity(chain.nodes.len() * 2 + 4);
    let mut pos = cur;

    // 1. Entry connector from `cur` to `chain.nodes[0]` (lift vertically first, then traverse).
    let (n0_xy, n0_depth) = chain.nodes[0];
    let first_edge_z = safe_z(chain.edge_min_depths[0]);
    let entry_z = safe_z(n0_depth).max(first_edge_z).max(pos[2]).min(z0 - 0.05);
    if entry_z < pos[2] - 1e-9 {
        return None;
    }
    push_z_move(&mut segs, &mut pos, entry_z, tool.plunge);
    push_xy_move(&mut segs, &mut pos, n0_xy, tool.feed);

    // 2. Traverse each candidate edge at a depth no deeper than its safe ceiling:
    //    always lift vertically BEFORE entering a shallower edge!
    for (edge_idx, &edge_min_depth) in chain.edge_min_depths.iter().enumerate() {
        let (v_xy, _) = chain.nodes[edge_idx + 1];
        let z_edge = safe_z(edge_min_depth);
        if pos[2] < z_edge {
            push_z_move(&mut segs, &mut pos, z_edge, tool.plunge);
        }
        // Traverse horizontally at `pos[2]` (guaranteed >= z_edge, i.e., shallower or equal).
        if dist2_xy([pos[0], pos[1]], v_xy) > 1e-12 {
            let to = [v_xy[0], v_xy[1], pos[2]];
            let fd = cut_feed(pos, to, tool);
            segs.push(TransitionSeg {
                from: pos,
                to,
                rapid: false,
                feed: fd,
                kind: MoveKind::Link,
            });
            pos = to;
        }
    }

    // 3. Exit connector from last chain node to `entry` XY (lift vertically first, then traverse).
    let target_xy = [entry[0], entry[1]];
    if dist2_xy([pos[0], pos[1]], target_xy) > 1e-12 {
        let z_end = pos[2].max(entry[2]).min(z0 - 0.05);
        if z_end < pos[2] - 1e-9 {
            return None;
        }
        push_z_move(&mut segs, &mut pos, z_end, tool.plunge);
        push_xy_move(&mut segs, &mut pos, target_xy, tool.feed);
    }

    Some(ValidatedTransition { segs, end: pos })
}

/// Strictly validate EVERY concrete segment of a candidate transition (plus the final vertical
/// approach/plunge `[plan.end -> entry]`).
///
/// - `require_stock_cleared == true`: every below-stock non-vertical segment (and every below-stock
///   descending segment) MUST be proven 100% cleared by committed `StockEvidence`.
/// - `require_stock_cleared == false` (legacy short stay-down `<= link_step` only): requires
///   `seg_clear_of_obstacles` + `boundary_permits_with_shank` + depth `<= pass_depth`.
#[allow(clippy::too_many_arguments)]
pub(super) fn validate_transition(
    plan: &ValidatedTransition,
    entry: [f64; 3],
    z0: f64,
    pass_depth: f64,
    require_stock_cleared: bool,
    boundary: &Boundary,
    geo: &ToolGeo,
    obs: &ObstacleChecker<'_>,
    stock: &StockEvidence,
    scratch: &mut Vec<u32>,
) -> bool {
    if !obs.obstacles_known {
        return false;
    }
    // Verify endpoint alignment and final plunge obstacle clearance.
    if dist2_xy([plan.end[0], plan.end[1]], [entry[0], entry[1]]) > 1e-9 {
        return false;
    }
    if !obs.seg_clear_of_obstacles(plan.end, entry) {
        return false;
    }

    for s in &plan.segs {
        // No speculative low-Z rapid movements are ever permitted.
        if s.rapid && (s.from[2] < z0 - 1e-6 || s.to[2] < z0 - 1e-6) {
            return false;
        }
        if !obs.seg_clear_of_obstacles(s.from, s.to) {
            return false;
        }
        let below_stock = s.from[2] < z0 - 1e-6 || s.to[2] < z0 - 1e-6;
        if !below_stock {
            continue;
        }
        let da = (z0 - s.from[2]).max(0.0);
        let db = (z0 - s.to[2]).max(0.0);
        let a_xy = [s.from[0], s.from[1]];
        let b_xy = [s.to[0], s.to[1]];
        let has_xy = dist2_xy(a_xy, b_xy) > 1e-12;
        let descends = s.to[2] < s.from[2] - 1e-9;

        if has_xy {
            if !obs.boundary_permits_with_shank(boundary, geo, a_xy, da, b_xy, db) {
                return false;
            }
            if require_stock_cleared {
                if !stock.is_cone_segment_cleared(a_xy, da, b_xy, db, geo, obs, scratch) {
                    return false;
                }
            } else {
                // Legacy short stay-down link: never deeper than pass_depth unless proven cleared.
                let within_pd = da <= pass_depth + 1e-6 && db <= pass_depth + 1e-6;
                if !within_pd && !stock.is_cone_segment_cleared(a_xy, da, b_xy, db, geo, obs, scratch) {
                    return false;
                }
            }
        } else if descends
            && require_stock_cleared
            && !stock.is_cone_segment_cleared(a_xy, da, b_xy, db, geo, obs, scratch)
        {
            return false;
        }
    }

    true
}

/// Evaluate all legal transition candidates from `cur` to `entry` and return the fastest
/// proven-safe `ValidatedTransition` according to `MotionCost`.
#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath::strategy::vcarve) fn select_transition(
    cur: [f64; 3],
    entry: [f64; 3],
    allow_link: bool,
    link_step_sq: f64,
    z0: f64,
    sz: f64,
    pass_depth: f64,
    boundary: &Boundary,
    geo: &ToolGeo,
    tool: &Tool,
    cost: &MotionCost,
    obs: &ObstacleChecker<'_>,
    stock: &StockEvidence,
    allow_backtrack: bool,
    scratch: &mut Vec<u32>,
) -> ValidatedTransition {
    let here = [cur[0], cur[1]];
    let target = [entry[0], entry[1]];
    let d2 = dist2_xy(here, target);
    let mut best = ValidatedTransition::full_retract(cur, target, sz);
    let mut best_t = best.estimate_min(entry, cost);

    if !allow_link || !obs.obstacles_known {
        return best;
    }

    let in_cavity = cur[2] < z0 - 1e-6;

    // 1. Legacy short stay-down link (<= link_step), consistently validated with obstacles,
    //    machine XY/Z limits, holder-vs-stock/clamps, and boundary+shank envelope.
    if in_cavity && d2 <= link_step_sq {
        let link_z = cur[2].max(entry[2]).max(z0 - pass_depth);
        if link_z < z0 {
            if let Some(cand) = build_lift_traverse(cur, target, link_z, tool.plunge, tool.feed) {
                let t = cand.estimate_min(entry, cost);
                if t + 1e-9 < best_t
                    && validate_transition(
                        &cand, entry, z0, pass_depth, false, boundary, geo, obs, stock, scratch,
                    )
                {
                    best_t = t;
                    best = cand;
                }
            }
        }
    }

    // 2. Direct stay-down feed link through proven cleared stock (removes fixed 0.45 mm cap).
    let sharp = geo.cone && geo.rt == 0.0;
    if in_cavity && sharp && stock.has_sweeps() && d2 <= 90.0 * 90.0 {
        let deepest_z = cur[2].max(entry[2]).min(z0 - 0.05);
        let mut z_probes = [f64::NAN; 5];
        let mut n_probes = 0usize;
        let mut push_probe = |z: f64| {
            if z < z0 - 0.02
                && z >= cur[2] - 1e-9
                && n_probes < z_probes.len()
                && !z_probes[..n_probes].iter().any(|&p| (p - z).abs() < 0.05)
            {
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
            if let Some(cand) = build_lift_traverse(cur, target, link_z, tool.plunge, tool.feed) {
                let t = cand.estimate_min(entry, cost);
                if t + 1e-9 >= best_t {
                    continue;
                }
                if validate_transition(
                    &cand, entry, z0, pass_depth, true, boundary, geo, obs, stock, scratch,
                ) {
                    best_t = t;
                    best = cand;
                    break;
                }
            }
        }
    }

    // 3. Backtrack along candidate chain from TraversedGraph, with EVERY segment independently
    //    proven cleared by committed StockEvidence, Boundary+shank, and ObstacleChecker.
    if in_cavity
        && allow_backtrack
        && sharp
        && stock.traversed.edge_count() > 0
        && d2 > link_step_sq
        && d2 <= MAX_BACKTRACK_LEN_MM * MAX_BACKTRACK_LEN_MM
    {
        let lb_xy = cost.move_min(cur, [target[0], target[1], cur[2]], false, tool.feed)
            + cost.plunge_from_min([target[0], target[1], cur[2]], entry[2]);
        if lb_xy + 1e-9 < best_t {
            if let Some(cand) = build_backtrack_candidate(cur, entry, z0, tool, stock) {
                let t = cand.estimate_min(entry, cost);
                if t + 1e-9 < best_t
                    && validate_transition(
                        &cand, entry, z0, pass_depth, true, boundary, geo, obs, stock, scratch,
                    )
                {
                    best_t = t;
                    best = cand;
                }
            }
        }
    }

    // 4. Validated above-stock partial retract + horizontal feed traverse (G1, never G0 rapid).
    if let Some(z_partial) = obs.above_stock_partial_z() {
        if cur[2] < z_partial - 1e-6 {
            if let Some(cand) = build_lift_traverse(cur, target, z_partial, tool.feed, tool.feed) {
                let t = cand.estimate_min(entry, cost);
                if t + 1e-9 < best_t
                    && validate_transition(
                        &cand, entry, z0, pass_depth, true, boundary, geo, obs, stock, scratch,
                    )
                {
                    best = cand;
                }
            }
        }
    }

    best
}
