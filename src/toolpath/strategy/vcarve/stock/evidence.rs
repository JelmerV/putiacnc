//! Operation-local record of actually committed cutter sweeps with zero-clone checkpoint/rollback.

use super::dist2_xy;
use super::grid::{GridCheckpoint, SweepGrid};
use super::traversed::{TraversedCheckpoint, TraversedGraph};
use crate::toolpath::oppath::Item;
use crate::toolpath::ToolGeo;

/// Hard cap on stored committed sweeps (conservative stop-recording beyond cap).
const MAX_SWEEPS: usize = 200_000;

#[derive(Clone, Copy, Debug)]
pub(super) enum SweepTool {
    Flat { radius: f64 },
    SharpCone { tan_half: f64, max_radius: f64 },
}

/// One actually-committed cutting segment in stock-relative positive depth coordinates (`a[2], b[2] >= 0`).
#[derive(Clone, Copy, Debug)]
pub(super) struct CommittedSweep {
    pub(super) a: [f64; 3],
    pub(super) b: [f64; 3],
    pub(super) tool: SweepTool,
}

impl CommittedSweep {
    #[inline]
    pub(super) fn max_radius(&self) -> f64 {
        match self.tool {
            SweepTool::Flat { radius } => radius,
            SweepTool::SharpCone {
                tan_half,
                max_radius,
            } => (self.a[2].max(self.b[2]) * tan_half).min(max_radius),
        }
    }

    /// Conservative sufficient check: returns true if a single cross-section along this committed
    /// sweep strictly contains the disk `B(center, need_r)` at depth `need_h` (margins already
    /// folded into `need_r` and `need_h`).
    #[inline]
    pub(super) fn covers_disk_at(&self, center: [f64; 2], need_r: f64, need_h: f64) -> bool {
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
                let (t0, t1) = if da >= need_h && db >= need_h {
                    (0.0, 1.0)
                } else {
                    let denom = db - da;
                    if denom.abs() <= 1e-12 {
                        return false;
                    }
                    let tc = ((need_h - da) / denom).clamp(0.0, 1.0);
                    if da >= need_h {
                        (0.0, tc)
                    } else {
                        (tc, 1.0)
                    }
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
            SweepTool::SharpCone {
                tan_half,
                max_radius,
            } => {
                let (dx, dy) = (self.b[0] - self.a[0], self.b[1] - self.a[1]);
                let l2 = dx * dx + dy * dy;
                let t_proj = if l2 <= 1e-12 {
                    0.0
                } else {
                    (((center[0] - self.a[0]) * dx + (center[1] - self.a[1]) * dy) / l2)
                        .clamp(0.0, 1.0)
                };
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
pub(in crate::toolpath::strategy::vcarve) struct StockCheckpoint {
    sweep_len: usize,
    grid_cp: GridCheckpoint,
    max_sweep_r: f64,
    min_flat_r: f64,
    max_flat_depth: f64,
    max_depth: f64,
    has_flat_sweeps: bool,
    overflowed: bool,
    traversed_cp: TraversedCheckpoint,
}

/// Operation-local conservative record of completed cutter sweeps, spatially indexed for fast
/// inner-approximation clearance queries.
pub(in crate::toolpath::strategy::vcarve) struct StockEvidence {
    pub(super) sweeps: Vec<CommittedSweep>,
    pub(super) grid: SweepGrid,
    pub(super) max_sweep_r: f64,
    pub(super) min_flat_r: f64,
    pub(super) max_flat_depth: f64,
    pub(super) max_depth: f64,
    pub(super) has_flat_sweeps: bool,
    overflowed: bool,
    recording_rollback: bool,
    /// Committed flat-mill layer depths (positive, sorted ascending) for stay-down Z probes.
    flat_depths: Vec<f64>,
    /// Candidate-generator graph of already-committed V-bit edges (never trusted as clearance proof).
    pub(super) traversed: TraversedGraph,
}

impl StockEvidence {
    #[cfg(test)]
    pub(in crate::toolpath::strategy::vcarve) fn new() -> Self {
        Self::with_cell(4.0)
    }

    pub(in crate::toolpath::strategy::vcarve) fn with_cell(cell: f64) -> Self {
        Self {
            sweeps: Vec::new(),
            grid: SweepGrid::new(cell),
            max_sweep_r: 0.0,
            min_flat_r: f64::INFINITY,
            max_flat_depth: 0.0,
            max_depth: 0.0,
            has_flat_sweeps: false,
            overflowed: false,
            recording_rollback: false,
            flat_depths: Vec::new(),
            traversed: TraversedGraph::new(),
        }
    }

    #[inline]
    pub(in crate::toolpath::strategy::vcarve) fn has_sweeps(&self) -> bool {
        !self.sweeps.is_empty()
    }

    #[inline]
    pub(super) fn flat_depths(&self) -> &[f64] {
        &self.flat_depths
    }

    /// Begin a speculative transaction that can be rolled back without cloning the grid.
    pub(in crate::toolpath::strategy::vcarve) fn checkpoint(&mut self) -> StockCheckpoint {
        self.recording_rollback = true;
        StockCheckpoint {
            sweep_len: self.sweeps.len(),
            grid_cp: self.grid.checkpoint(),
            max_sweep_r: self.max_sweep_r,
            min_flat_r: self.min_flat_r,
            max_flat_depth: self.max_flat_depth,
            max_depth: self.max_depth,
            has_flat_sweeps: self.has_flat_sweeps,
            overflowed: self.overflowed,
            traversed_cp: self.traversed.checkpoint(),
        }
    }

    /// Undo every sweep and traversed edge recorded after `cp`.
    pub(in crate::toolpath::strategy::vcarve) fn rollback(&mut self, cp: StockCheckpoint) {
        self.sweeps.truncate(cp.sweep_len);
        self.grid.rollback(cp.grid_cp);
        self.max_sweep_r = cp.max_sweep_r;
        self.min_flat_r = cp.min_flat_r;
        self.max_flat_depth = cp.max_flat_depth;
        self.max_depth = cp.max_depth;
        self.has_flat_sweeps = cp.has_flat_sweeps;
        self.overflowed = cp.overflowed;
        self.traversed.rollback(cp.traversed_cp);
        if cp.grid_cp.log_len == 0 {
            self.recording_rollback = false;
        }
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
        let lo = [
            sweep.a[0].min(sweep.b[0]) - r,
            sweep.a[1].min(sweep.b[1]) - r,
        ];
        let hi = [
            sweep.a[0].max(sweep.b[0]) + r,
            sweep.a[1].max(sweep.b[1]) + r,
        ];
        if !self.grid.insert_aabb(id, lo, hi) {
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
    }

    /// Record ONLY actually emitted flat-end-mill cutting moves from `items` starting at `start`.
    pub(in crate::toolpath::strategy::vcarve) fn record_committed_flat_moves(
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
    pub(in crate::toolpath::strategy::vcarve) fn record_v_move(
        &mut self,
        a: [f64; 3],
        b: [f64; 3],
        z0: f64,
        geo: &ToolGeo,
    ) {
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
            tool: SweepTool::SharpCone {
                tan_half: geo.tn,
                max_radius: geo.r,
            },
        });
        if dist2_xy([a[0], a[1]], [b[0], b[1]]) > 1e-6 && da > 1e-6 && db > 1e-6 {
            self.traversed
                .add_edge([a[0], a[1]], da, [b[0], b[1]], db, self.recording_rollback);
        }
    }
}
