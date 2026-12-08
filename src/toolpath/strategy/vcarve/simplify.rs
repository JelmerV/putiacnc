//! Bounded, deterministic XYZ trajectory simplification for V-carve toolpaths (Phase 6).
//!
//! Simplifies consecutive collinear or smoothly varying XYZ segments while independently
//! bounding XY error, Z error, and continuous swept-cone envelope deviation (`Boundary::permits_cone`).
//!
//! Safety and quality guarantees:
//! - Preserves endpoints, closed-loop seams, stage/provenance (`SegmentKind`) boundaries,
//!   sharp XY corners/cusps (`> 18°`), depth extrema, flat-cap transitions, zero-depth tips,
//!   and roughing pass-depth threshold crossings (`k * pass_depth`).
//! - On `VRough` paths, caps upward Z lift (`<= 0.002 mm`) so subsequent roughing/finishing
//!   axial-increment proofs never weaken.
//! - Uses iterative explicit-stack Douglas-Peucker (no recursion) with explicit work budgets
//!   and inner-loop `Cancel` checks.
//! - Keeps exact original vertices (and bounds curved constant-Z chord length) so post-level
//!   arc fitting (`crate::arcs`) continues to fit G2/G3 arcs cleanly on circular contours.
//! - Keeps nonlinear cutter profiles (`!geo.cone || geo.rt > 0.0`) conservative: constant-Z
//!   collinear merging only, validated with `Boundary::permits_flat`.

use super::medial::Boundary;
use super::route::{PathRole, SegmentKind, Stage, StageTask, VPath};
use crate::toolpath::oppath::{Cancel, GenError};
use crate::toolpath::ToolGeo;

/// Independent tolerances and limits for deterministic XYZ polyline simplification.
#[derive(Clone, Copy, Debug)]
pub(super) struct SimplifyConfig {
    /// Maximum allowed XY perpendicular deviation (mm); kept strictly inside `CHORD_TOLERANCE` (0.015 mm).
    pub(super) xy_tol_mm: f64,
    /// Maximum allowed axial Z deviation (mm).
    pub(super) z_tol_mm: f64,
    /// Maximum allowed combined swept-cone radial envelope deviation (mm).
    pub(super) env_tol_mm: f64,
    /// Maximum upward Z shift (mm) allowed on roughing paths so later axial-increment proofs hold.
    pub(super) rough_floor_raise_tol_mm: f64,
    /// Minimum XY turn angle (degrees) treated as a protected sharp corner/cusp.
    pub(super) corner_angle_deg: f64,
    /// Maximum stack/evaluation operations per polyline before returning conservatively.
    pub(super) max_ops: usize,
}

impl Default for SimplifyConfig {
    fn default() -> Self {
        Self {
            xy_tol_mm: 0.012,
            z_tol_mm: 0.010,
            env_tol_mm: 0.012,
            rough_floor_raise_tol_mm: 0.002,
            corner_angle_deg: 20.0,
            max_ops: 500_000,
        }
    }
}

/// Mark every vertex index that must NEVER be removed by simplification:
/// endpoints, `SegmentKind` transitions, sharp XY corners, prominent Z extrema,
/// cap plateau transitions, zero-depth tips, and roughing threshold crossings (`k * pass_depth`).
///
/// Tiny polygon-chord micro-ripples in Z (`< 0.5 * z_tol`) are intentionally NOT hard-pinned here;
/// Douglas-Peucker still enforces `|z_k - z_interp| <= z_tol` on every interior vertex so every
/// genuine depth extremum is preserved within tolerance.
fn mark_protected(
    pts: &[[f64; 3]],
    seg_kinds: &[SegmentKind],
    pass_depth: f64,
    cos_corner: f64,
    z_tol: f64,
) -> Vec<bool> {
    let n = pts.len();
    let mut prot = vec![false; n];
    if n == 0 {
        return prot;
    }
    prot[0] = true;
    prot[n - 1] = true;
    if n < 3 {
        return prot;
    }
    let min_ext_dz = (z_tol * 0.5).max(0.004);

    for i in 1..(n - 1) {
        // 1. Stage/provenance boundary.
        if seg_kinds.get(i - 1) != seg_kinds.get(i) {
            prot[i] = true;
            continue;
        }
        let prev = pts[i - 1];
        let cur = pts[i];
        let next = pts[i + 1];

        // 2. Sharp XY corner, cusp, or direction reversal.
        let ux = cur[0] - prev[0];
        let uy = cur[1] - prev[1];
        let vx = next[0] - cur[0];
        let vy = next[1] - cur[1];
        let lu = ux.hypot(uy);
        let lv = vx.hypot(vy);
        if lu <= 1e-9 || lv <= 1e-9 {
            // Protect genuine vertical plunges/retracts; allow degenerate duplicate points to collapse.
            if (cur[2] - prev[2]).abs() > 1e-6 || (next[2] - cur[2]).abs() > 1e-6 {
                prot[i] = true;
            }
            continue;
        }
        let cos_a = (ux * vx + uy * vy) / (lu * lv);
        if cos_a < cos_corner {
            prot[i] = true;
            continue;
        }

        // 3. Prominent depth extremum or flat-cap plateau transition.
        let dz1 = cur[2] - prev[2];
        let dz2 = next[2] - cur[2];
        if dz1 * dz2 < 0.0 && dz1.abs().max(dz2.abs()) >= min_ext_dz {
            prot[i] = true;
            continue;
        }
        let flat1 = dz1.abs() <= 1e-6;
        let flat2 = dz2.abs() <= 1e-6;
        if flat1 != flat2 && dz1.abs().max(dz2.abs()) >= min_ext_dz {
            prot[i] = true;
            continue;
        }

        // 4. Zero-depth tip or roughing pass-depth threshold crossing.
        let d = -cur[2];
        if d <= 1e-4 && (-prev[2] > 1e-4 || -next[2] > 1e-4) {
            prot[i] = true;
            continue;
        }
        if pass_depth > 1e-6 && d > 1e-4 && !(flat1 && flat2) {
            let k = (d / pass_depth).round();
            if k >= 1.0 && (d - k * pass_depth).abs() <= 1e-4 {
                prot[i] = true;
            }
        }
    }
    prot
}

/// Evaluate whether replacing the polyline span `pts[lo..=hi]` with the single straight segment
/// `pts[lo] -> pts[hi]` satisfies all independent XY, Z, swept-envelope, roughing-floor, and
/// continuous boundary clearance proofs.
///
/// Returns `(true, 0)` if accepted, or `(false, split_idx)` identifying the worst violating
/// interior vertex (or midpoint if continuous boundary validation failed).
#[allow(clippy::too_many_arguments)]
fn check_chord(
    pts: &[[f64; 3]],
    lo: usize,
    hi: usize,
    role: PathRole,
    is_rough: bool,
    sharp: bool,
    pass_depth: f64,
    boundary: &Boundary,
    geo: &ToolGeo,
    cfg: &SimplifyConfig,
) -> (bool, usize) {
    let a = pts[lo];
    let b = pts[hi];
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l2 = dx * dx + dy * dy;
    let len_xy = l2.sqrt();
    let dz = b[2] - a[2];
    let constant_z = dz.abs() <= 1e-6;

    // Conservative fallback for nonlinear tools: constant-Z collinear simplification only.
    if !sharp && !constant_z {
        return (false, (lo + hi) / 2);
    }
    let max_d = (-a[2]).max(-b[2]).max(0.0);
    // Multi-pass Medial paths have independently extracted VRough subgraphs and VFinish paths,
    // so bound their lateral shift proportional to `geo.tn` to preserve axial stepdown alignment
    // even on steep V-bits. WallPerimeter and FloorInterior reuse the exact same simplified XY
    // vertices across every depth level, so lateral pass-to-pass mismatch is identically zero and
    // full `cfg.xy_tol_mm` is safe (and keeps exact original vertices on circles for post arc fitting).
    let xy_tol = if !sharp {
        cfg.xy_tol_mm.min(0.002)
    } else if role == PathRole::Medial && (is_rough || max_d > pass_depth + 1e-4) {
        (0.004 * geo.tn).clamp(0.0015, cfg.xy_tol_mm)
    } else {
        cfg.xy_tol_mm
    };
    let z_tol = if is_rough { cfg.z_tol_mm.min(0.004) } else { cfg.z_tol_mm };
    let env_tol = if role == PathRole::Medial && is_rough {
        cfg.env_tol_mm.min(0.006)
    } else {
        cfg.env_tol_mm
    };

    let mut worst_ratio = 0.0_f64;
    let mut worst_idx = (lo + hi) / 2;
    let mut max_xy_err = 0.0_f64;

    for (k, &p) in pts.iter().enumerate().take(hi).skip(lo + 1) {
        if !sharp && (p[2] - a[2]).abs() > 1e-6 {
            return (false, k);
        }
        let (t, xy_err) = if l2 <= 1e-12 {
            (0.0, (p[0] - a[0]).hypot(p[1] - a[1]))
        } else {
            let t_raw = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2;
            if !(-1e-4..=1.0 + 1e-4).contains(&t_raw) {
                // Non-monotonic projection along chord: must split here.
                return (false, k);
            }
            let t = t_raw.clamp(0.0, 1.0);
            let qx = a[0] + dx * t;
            let qy = a[1] + dy * t;
            (t, (p[0] - qx).hypot(p[1] - qy))
        };
        max_xy_err = max_xy_err.max(xy_err);

        let z_interp = a[2] + dz * t;
        let z_err = (p[2] - z_interp).abs();
        let env_err = if sharp { xy_err + z_err * geo.tn } else { xy_err };

        // On roughing paths, never allow the simplified segment to rise significantly above
        // the original roughing bottom (which would increase fresh axial depth on the next pass).
        let rough_ratio = if is_rough && z_interp > p[2] + cfg.rough_floor_raise_tol_mm {
            (z_interp - p[2]) / cfg.rough_floor_raise_tol_mm
        } else {
            0.0
        };

        let ratio = (xy_err / xy_tol)
            .max(z_err / z_tol)
            .max(env_err / env_tol)
            .max(rough_ratio);
        if ratio > worst_ratio {
            worst_ratio = ratio;
            worst_idx = k;
        }
    }

    if worst_ratio > 1.0 {
        return (false, worst_idx);
    }

    // For genuinely curved constant-Z runs (e.g. circles), keep individual chords <= 2.0 mm
    // so post-level arc fitting (`crate::arcs`) retains enough on-circle points (>= 4) and low sagitta.
    if constant_z && max_xy_err > 1e-4 && len_xy > 2.0 {
        return (false, worst_idx);
    }

    // Continuous swept-envelope boundary clearance revalidation.
    let da = (-a[2]).max(0.0);
    let db = (-b[2]).max(0.0);
    let boundary_ok = if sharp {
        boundary.permits_cone([a[0], a[1]], [b[0], b[1]], geo.r_at(da), geo.r_at(db))
    } else {
        boundary.permits_flat([a[0], a[1]], [b[0], b[1]], geo.r_at(da.max(db)))
    };
    if !boundary_ok {
        return (false, worst_idx);
    }

    (true, 0)
}

/// Deterministically simplify a single `VPath` within the tolerances and budgets of `cfg`,
/// preserving protected samples, provenance (`SegmentKind`), closure, and continuous clearance.
pub(super) fn simplify_vpath(
    vp: &VPath,
    boundary: &Boundary,
    geo: &ToolGeo,
    pass_depth: f64,
    cfg: &SimplifyConfig,
    cancel: &Cancel,
) -> Result<VPath, GenError> {
    if cancel.is_cancelled() {
        return Err(GenError::Cancelled);
    }
    let n = vp.points.len();
    if n < 3 {
        return Ok(vp.clone());
    }
    let sharp = geo.cone && geo.rt == 0.0;
    let is_rough = matches!(vp.stage, Stage::VRough(_));
    let cos_corner = cfg.corner_angle_deg.to_radians().cos();
    let prot = mark_protected(&vp.points, &vp.seg_kinds, pass_depth, cos_corner, cfg.z_tol_mm);

    let mut keep = vec![false; n];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut ops = 0usize;

    // Collect protected anchor indices; simplify each span [anchor[m], anchor[m+1]] independently.
    let mut prev_anchor = 0usize;
    keep[0] = true;
    for (idx, &is_prot) in prot.iter().enumerate().skip(1) {
        if !is_prot {
            continue;
        }
        keep[idx] = true;
        if idx > prev_anchor + 1 {
            stack.push((prev_anchor, idx));
            while let Some((lo, hi)) = stack.pop() {
                ops += 1;
                if ops.is_multiple_of(1024) && cancel.is_cancelled() {
                    return Err(GenError::Cancelled);
                }
                if hi <= lo + 1 {
                    continue;
                }
                if ops > cfg.max_ops {
                    // Budget exhausted: conservatively retain all remaining interior vertices.
                    for k in (lo + 1)..hi {
                        keep[k] = true;
                    }
                    while let Some((rlo, rhi)) = stack.pop() {
                        for k in (rlo + 1)..rhi {
                            keep[k] = true;
                        }
                    }
                    break;
                }
                let (ok, split_idx) = check_chord(
                    &vp.points, lo, hi, vp.role, is_rough, sharp, pass_depth, boundary, geo, cfg,
                );
                if !ok {
                    keep[split_idx] = true;
                    if hi > split_idx + 1 {
                        stack.push((split_idx, hi));
                    }
                    if split_idx > lo + 1 {
                        stack.push((lo, split_idx));
                    }
                }
            }
        }
        prev_anchor = idx;
    }

    let kept_count = keep.iter().filter(|&&k| k).count();
    if kept_count >= n {
        return Ok(vp.clone());
    }

    // Materialize simplified points and preserved segment provenance.
    let mut out_pts = Vec::with_capacity(kept_count);
    let mut out_kinds = Vec::with_capacity(kept_count.saturating_sub(1));
    let mut prev_kept: Option<usize> = None;
    for (i, &k) in keep.iter().enumerate() {
        if !k {
            continue;
        }
        if let Some(p_idx) = prev_kept {
            // Every segment inside a span between protected anchors has identical SegmentKind.
            let kind = vp
                .seg_kinds
                .get(p_idx)
                .copied()
                .unwrap_or(SegmentKind::RequiredEngraving);
            out_kinds.push(kind);
        }
        out_pts.push(vp.points[i]);
        prev_kept = Some(i);
    }

    Ok(VPath::with_provenance(
        out_pts,
        out_kinds,
        vp.role,
        vp.stage,
        vp.reversible,
    ))
}

/// Deterministically simplify every candidate path in a `StageTask` slice.
/// When `medial_only` is true, only `PathRole::Medial` tasks are simplified (contour tasks
/// were already simplified once at full target depth before depth-level splitting).
pub(super) fn simplify_stage_tasks(
    tasks: &mut [StageTask],
    boundary: &Boundary,
    geo: &ToolGeo,
    pass_depth: f64,
    cfg: &SimplifyConfig,
    medial_only: bool,
    cancel: &Cancel,
) -> Result<(), GenError> {
    for (i, task) in tasks.iter_mut().enumerate() {
        if i.is_multiple_of(64) && cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        if medial_only && task.primary.role != PathRole::Medial {
            continue;
        }
        task.primary = simplify_vpath(&task.primary, boundary, geo, pass_depth, cfg, cancel)?;
        if let Some(alt) = &task.alt {
            task.alt = Some(simplify_vpath(alt, boundary, geo, pass_depth, cfg, cancel)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::Path;
    use crate::model::Tool;
    use crate::toolpath::geom::S;
    use crate::toolpath::strategy::vcarve::route::PathRole;

    fn sharp_90_geo() -> ToolGeo {
        let t = Tool {
            id: "v90".into(),
            name: "90 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 20.0,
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
        ToolGeo::new(&t)
    }

    fn big_boundary() -> Boundary {
        let s = S as i64;
        let rect: Path = vec![[-100 * s, -100 * s], [200 * s, -100 * s], [200 * s, 200 * s], [-100 * s, 200 * s]];
        Boundary::new(&[rect])
    }

    #[test]
    fn simplifies_dense_linear_ramp_while_preserving_corner_extremum_threshold_and_stage() {
        let geo = sharp_90_geo();
        let boundary = big_boundary();
        let cfg = SimplifyConfig::default();
        let cancel = Cancel::never();

        // Build a 101-point polyline with:
        // - linear ramp 0..20 mm from z=0 to z=-4 (crosses threshold z=-2 at x=10)
        // - sharp 90 deg corner at (20, 0, -4)
        // - flat plateau to (40, 0, -4) with a provenance change at x=30
        let mut pts = Vec::new();
        let mut kinds = Vec::new();
        for i in 0..=40 {
            let x = i as f64 * 0.5;
            let z = -x * 0.2; // z = -2.0 at i = 20 (x = 10.0), z = -4.0 at i = 40 (x = 20.0)
            pts.push([x, 0.0, z]);
            if i > 0 {
                kinds.push(SegmentKind::RequiredEngraving);
            }
        }
        for i in 1..=40 {
            let y = i as f64 * 0.5;
            pts.push([20.0, y, -4.0]);
            kinds.push(if i <= 20 {
                SegmentKind::RequiredEngraving
            } else {
                SegmentKind::RepeatedTraversal
            });
        }
        let vp = VPath::with_provenance(pts, kinds, PathRole::Medial, Stage::VFinish, true);
        let orig_len = vp.points.len();
        let simp = simplify_vpath(&vp, &boundary, &geo, 2.0, &cfg, &cancel).unwrap();

        assert!(simp.points.len() <= 6, "81 collinear/ramp points should collapse to <= 6 anchors, got {}", simp.points.len());
        assert!(orig_len > 70);
        // Must retain threshold (10, 0, -2), sharp corner (20, 0, -4), provenance boundary (20, 10, -4), and endpoints.
        assert!(simp.points.iter().any(|p| (p[0] - 10.0).abs() < 1e-6 && (p[2] + 2.0).abs() < 1e-6));
        assert!(simp.points.iter().any(|p| (p[0] - 20.0).abs() < 1e-6 && p[1].abs() < 1e-6 && (p[2] + 4.0).abs() < 1e-6));
        assert!(simp.points.iter().any(|p| (p[0] - 20.0).abs() < 1e-6 && (p[1] - 10.0).abs() < 1e-6));
        assert!(simp.seg_kinds.contains(&SegmentKind::RequiredEngraving));
        assert!(simp.seg_kinds.contains(&SegmentKind::RepeatedTraversal));
    }

    #[test]
    fn rejects_chord_that_violates_narrow_boundary_clearance() {
        let geo = sharp_90_geo();
        let cfg = SimplifyConfig::default();
        let cancel = Cancel::never();
        let s = S as i64;
        // Narrow 40x10 corridor with a notch intruding down to y=5.5 at x=20:
        // a direct chord from (10, 5, -3) to (30, 5, -3) would clip the notch wall!
        let poly: Path = vec![
            [0, 0],
            [40 * s, 0],
            [40 * s, 10 * s],
            [21 * s, 10 * s],
            [20 * s, (5.5 * S) as i64],
            [19 * s, 10 * s],
            [0, 10 * s],
        ];
        let boundary = Boundary::new(&[poly]);
        let vp = VPath::with_role(
            vec![[10.0, 5.0, -3.0], [20.0, 4.997, -2.0], [30.0, 5.0, -3.0]],
            PathRole::Medial,
            true,
        );
        let simp = simplify_vpath(&vp, &boundary, &geo, 2.0, &cfg, &cancel).unwrap();
        assert_eq!(simp.points.len(), 3, "boundary violation must preserve interior safety vertex");
    }

    #[test]
    fn budget_exhaustion_is_conservative_and_cancellation_stops_promptly() {
        let geo = sharp_90_geo();
        let boundary = big_boundary();
        let pts: Vec<[f64; 3]> = (0..500)
            .map(|i| {
                let x = i as f64 * 0.2;
                let y = (x * 0.15).sin() * 2.0;
                [x, y, -2.0]
            })
            .collect();
        let vp = VPath::with_role(pts, PathRole::FloorInterior, true);

        // Tight op budget must conservatively keep vertices and never drop required geometry.
        let mut tiny_cfg = SimplifyConfig::default();
        tiny_cfg.max_ops = 1;
        let kept = simplify_vpath(&vp, &boundary, &geo, 2.0, &tiny_cfg, &Cancel::never()).unwrap();
        assert_eq!(kept.points.len(), vp.points.len());

        // Pre-triggered cancel stops cleanly with GenError::Cancelled.
        let cancel = Cancel::new();
        cancel.cancel();
        let res = simplify_vpath(&vp, &boundary, &geo, 2.0, &SimplifyConfig::default(), &cancel);
        assert!(matches!(res, Err(GenError::Cancelled)));
    }

    #[test]
    fn nonlinear_rounded_tip_simplifies_constant_z_only_and_is_deterministic() {
        let t = Tool {
            id: "v90r".into(),
            name: "90 deg rounded".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 20.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 2.0,
            notes: String::new(),
            tip: 0.5,
            arc: 0.0,
            concave: false,
            flute: 0.0,
            shank: 0.0,
            stick: 0.0,
            color: None,
            number: None,
            length_offset: None,
        };
        let geo = ToolGeo::new(&t);
        let boundary = big_boundary();
        let cfg = SimplifyConfig::default();
        let cancel = Cancel::never();

        // Variable-Z ramp must remain untouched for nonlinear profile.
        let ramp: Vec<[f64; 3]> = (0..20).map(|i| [i as f64, 0.0, -(i as f64) * 0.1]).collect();
        let vp_ramp = VPath::with_role(ramp.clone(), PathRole::OffsetFallback, true);
        let out_ramp = simplify_vpath(&vp_ramp, &boundary, &geo, 2.0, &cfg, &cancel).unwrap();
        assert_eq!(out_ramp.points.len(), ramp.len(), "nonlinear tool must not simplify variable-Z");

        // Constant-Z collinear run may still simplify safely and deterministically.
        let flat: Vec<[f64; 3]> = (0..20).map(|i| [i as f64, 0.0, -2.0]).collect();
        let vp_flat = VPath::with_role(flat, PathRole::OffsetFallback, true);
        let out1 = simplify_vpath(&vp_flat, &boundary, &geo, 2.0, &cfg, &cancel).unwrap();
        let out2 = simplify_vpath(&vp_flat, &boundary, &geo, 2.0, &cfg, &cancel).unwrap();
        assert_eq!(out1.points, out2.points);
        assert_eq!(out1.points.len(), 2);
    }
}
