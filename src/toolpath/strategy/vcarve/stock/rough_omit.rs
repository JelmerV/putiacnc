//! Proven-cleared V-bit roughing omission/clipping (preserving complete final engraving).

use super::dist2_xy;
use super::evidence::StockEvidence;
use super::obstacles::ObstacleChecker;
use crate::toolpath::oppath::{Cancel, GenError};
use crate::toolpath::strategy::vcarve::medial::CutPath;
use crate::toolpath::strategy::vcarve::route::{PathRole, SegmentKind, StageTask, VPath};
use crate::toolpath::ToolGeo;

impl StockEvidence {
    /// Clip a `VRough` path against proven-cleared prior sweeps (e.g. committed flat-end-mill
    /// sweeps), removing sub-intervals whose ENTIRE V-bit roughing cone is already cleared while
    /// preserving every uncleared interval.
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
        let mut sub_pts: Vec<[f64; 3]> = Vec::with_capacity(vp.points.len());
        let mut sub_kinds: Vec<SegmentKind> = Vec::with_capacity(vp.seg_kinds.len());
        sub_pts.push(vp.points[0]);
        for (si, w) in vp.points.windows(2).enumerate() {
            if si.is_multiple_of(256) && cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let kind = vp
                .seg_kinds
                .get(si)
                .copied()
                .unwrap_or(SegmentKind::Roughing);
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
            if self.is_cone_segment_cleared(
                [a[0], a[1]],
                da,
                [b[0], b[1]],
                db,
                geo,
                obs,
                &mut scratch,
            ) {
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
                        cur = Some((
                            si == 0,
                            vec![sub_pts[si], sub_pts[si + 1]],
                            vec![sub_kinds[si]],
                        ));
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
            let rev = if closed_run {
                false
            } else {
                vp.reversible || vp.role == PathRole::WallPerimeter
            };
            out.push(VPath::with_provenance(pts, kinds, vp.role, vp.stage, rev));
        }
        Ok(out)
    }

    /// Filter a `VRough` level's `StageTask` list against proven-cleared committed flat sweeps.
    pub(in crate::toolpath::strategy::vcarve) fn filter_rough_tasks(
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
                out.push(task.clone());
            } else {
                for vp in clipped {
                    out.push(StageTask::single(vp));
                }
            }
        }
        Ok(out)
    }
}
