use std::f64::consts::PI;

use crate::model::LoopData;

use super::S;

/// Bounding box `[x0, y0, x1, y1]` in mm.
pub fn bbox(l: &LoopData) -> Option<[f64; 4]> {
    if l.pts.len() < 2 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for c in l.pts.chunks_exact(2) {
        x0 = x0.min(c[0]);
        x1 = x1.max(c[0]);
        y0 = y0.min(c[1]);
        y1 = y1.max(c[1]);
    }
    Some([x0 as f64 / S, y0 as f64 / S, x1 as f64 / S, y1 as f64 / S])
}

pub fn bbox_many<'a>(ls: impl IntoIterator<Item = &'a LoopData>) -> Option<[f64; 4]> {
    let mut r: Option<[f64; 4]> = None;
    for l in ls {
        if let Some(b) = bbox(l) {
            r = Some(match r {
                None => b,
                Some(a) => [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ],
            });
        }
    }
    r
}

/// Corners sharper than this (interior angle) count as corners; the vertices of a flattened curve do not.
const SHARP: f64 = 150.0 * PI / 180.0;

pub(super) fn pts_mm(l: &LoopData) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect();
    p.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    if l.closed()
        && p.len() > 1
        && (p[0][0] - p[p.len() - 1][0]).hypot(p[0][1] - p[p.len() - 1][1]) < 1e-6
    {
        p.pop();
    }
    p
}

pub(super) type CornerInfo = (f64, [f64; 2], [f64; 2], f64, f64);

/// Interior angle at vertex `i` and the unit vectors towards its neighbours, if it is a corner.
pub(super) fn corner_at(p: &[[f64; 2]], i: usize, closed: bool) -> Option<CornerInfo> {
    let n = p.len();
    if n < 3 || (!closed && (i == 0 || i + 1 == n)) {
        return None;
    }
    let (a, v, b) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n]);
    let (da, db) = (
        (a[0] - v[0]).hypot(a[1] - v[1]),
        (b[0] - v[0]).hypot(b[1] - v[1]),
    );
    if da < 1e-6 || db < 1e-6 {
        return None;
    }
    let (ua, ub) = (
        [(a[0] - v[0]) / da, (a[1] - v[1]) / da],
        [(b[0] - v[0]) / db, (b[1] - v[1]) / db],
    );
    let phi = (ua[0] * ub[0] + ua[1] * ub[1]).clamp(-1.0, 1.0).acos();
    if !(0.05..=SHARP).contains(&phi) {
        return None;
    }
    Some((phi, ua, ub, da, db))
}

/// Number of sharp corners a shape has (circles and ellipses have none).
pub fn corner_count(l: &LoopData) -> usize {
    if l.cr.is_some() || l.el.is_some() {
        return 0;
    }
    let p = pts_mm(l);
    (0..p.len())
        .filter(|&i| corner_at(&p, i, l.closed()).is_some())
        .count()
}

pub fn has_corners(l: &LoopData) -> bool {
    corner_count(l) > 0
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-18 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// Distance in mm from a point to the outline.
pub fn dist_to_loop(l: &LoopData, p: [f64; 2]) -> f64 {
    let v: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect();
    if v.is_empty() {
        return f64::INFINITY;
    }
    if v.len() == 1 {
        return (p[0] - v[0][0]).hypot(p[1] - v[0][1]);
    }
    let mut d = f64::INFINITY;
    for w in v.windows(2) {
        d = d.min(seg_dist(p, w[0], w[1]));
    }
    if l.closed() {
        d = d.min(seg_dist(p, v[v.len() - 1], v[0]));
    }
    d
}

/// The points of a closed shape's outline as a ring (the first point repeated at the end), mm.
fn ring_mm(l: &LoopData) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect();
    if let Some(&f) = v.first() {
        v.push(f);
    }
    v
}

/// The point a fraction `f` (0 to 1) of the way round a closed shape's outline from its first point; `None` for an open shape or a point.
pub fn point_at_fraction(l: &LoopData, f: f64) -> Option<[f64; 2]> {
    if !l.closed() || l.pt.is_some() || l.pts.len() < 6 || !f.is_finite() {
        return None;
    }
    let ring = ring_mm(l);
    let total: f64 = ring
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    if total <= 0.0 {
        return None;
    }
    let mut left = f.rem_euclid(1.0) * total;
    for w in ring.windows(2) {
        let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        if left <= len && len > 0.0 {
            let t = left / len;
            return Some([
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ]);
        }
        left -= len;
    }
    ring.last().copied()
}

/// How far round a closed shape's outline (0 to 1, from its first point) the point of the outline nearest to `p` is, and that point.
pub fn fraction_at(l: &LoopData, p: [f64; 2]) -> Option<(f64, [f64; 2])> {
    if !l.closed() || l.pt.is_some() || l.pts.len() < 6 {
        return None;
    }
    let ring = ring_mm(l);
    let total: f64 = ring
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    if total <= 0.0 {
        return None;
    }
    let (mut best, mut along, mut walked) = ((f64::INFINITY, 0.0, ring[0]), 0.0, 0.0);
    for w in ring.windows(2) {
        let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p[0] - w[0][0]) * dx + (p[1] - w[0][1]) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [w[0][0] + dx * t, w[0][1] + dy * t];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if d < best.0 {
            best = (d, walked + t * len2.sqrt(), q);
            along = best.1;
        }
        walked += len2.sqrt();
    }
    Some(((along / total).rem_euclid(1.0), best.2))
}

pub fn point_in_loop(l: &LoopData, p: [f64; 2]) -> bool {
    if !l.closed() {
        return false;
    }
    let v: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect();
    let mut inside = false;
    let mut j = v.len().wrapping_sub(1);
    for i in 0..v.len() {
        let (a, b) = (v[i], v[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Index of the loop under `p`: nearest outline within `tol` mm, otherwise the smallest closed
/// shape that contains the point.
pub fn pick(loops: &[LoopData], p: [f64; 2], tol: f64) -> Option<usize> {
    pick_where(loops, p, tol, |_| true)
}

/// Like [`pick`], among the shapes `ok` accepts.
pub fn pick_where(
    loops: &[LoopData],
    p: [f64; 2],
    tol: f64,
    ok: impl Fn(&LoopData) -> bool,
) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, l) in loops.iter().enumerate().filter(|(_, l)| ok(l)) {
        let d = dist_to_loop(l, p);
        if d <= tol && best.is_none_or(|(_, bd)| d < bd) {
            best = Some((i, d));
        }
    }
    if let Some((i, _)) = best {
        return Some(i);
    }
    let mut inner: Option<(usize, f64)> = None;
    for (i, l) in loops.iter().enumerate().filter(|(_, l)| ok(l)) {
        if point_in_loop(l, p) {
            if let Some(b) = bbox(l) {
                let area = (b[2] - b[0]) * (b[3] - b[1]);
                if inner.is_none_or(|(_, a)| area < a) {
                    inner = Some((i, area));
                }
            }
        }
    }
    inner.map(|(i, _)| i)
}

/// Does the loop's bounding box lie fully inside the rectangle `[x0, y0, x1, y1]`?
pub fn inside_box(l: &LoopData, r: [f64; 4]) -> bool {
    bbox(l).is_some_and(|b| b[0] >= r[0] && b[1] >= r[1] && b[2] <= r[2] && b[3] <= r[3])
}

/// Whether any part of a shape touches the box, including a box wholly inside a closed shape.
/// Segment clipping avoids false positives from overlapping bounding boxes alone.
pub fn touches_box(l: &LoopData, r: [f64; 4]) -> bool {
    let Some(b) = bbox(l) else { return false };
    if b[2] < r[0] || b[0] > r[2] || b[3] < r[1] || b[1] > r[3] {
        return false;
    }
    let pts: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|p| [p[0] as f64 / S, p[1] as f64 / S])
        .collect();
    if pts
        .iter()
        .any(|p| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3])
    {
        return true;
    }
    let n = if l.closed() {
        pts.len()
    } else {
        pts.len().saturating_sub(1)
    };
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
        let mut hit = true;
        for axis in 0..2 {
            let d = b[axis] - a[axis];
            if d.abs() < 1e-12 {
                if a[axis] < r[axis] || a[axis] > r[axis + 2] {
                    hit = false;
                    break;
                }
            } else {
                let (u, v) = ((r[axis] - a[axis]) / d, (r[axis + 2] - a[axis]) / d);
                t0 = t0.max(u.min(v));
                t1 = t1.min(u.max(v));
                if t0 > t1 {
                    hit = false;
                    break;
                }
            }
        }
        if hit {
            return true;
        }
    }
    l.closed() && point_in_loop(l, [r[0], r[1]])
}

/// Closest point on a loop's outline: (point, distance, unit tangent), all in mm.
pub fn nearest_on_loop(l: &LoopData, p: [f64; 2]) -> Option<([f64; 2], f64, [f64; 2])> {
    let pts: Vec<[f64; 2]> = l
        .pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect();
    if pts.len() < 2 {
        return None;
    }
    let n = if l.closed() { pts.len() } else { pts.len() - 1 };
    let mut best: Option<([f64; 2], f64, [f64; 2])> = None;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        if l2 < 1e-18 {
            continue;
        }
        let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0);
        let q = [a[0] + t * dx, a[1] + t * dy];
        let d = (p[0] - q[0]).hypot(p[1] - q[1]);
        if best.is_none_or(|bb| d < bb.1) {
            let len = l2.sqrt();
            best = Some((q, d, [dx / len, dy / len]));
        }
    }
    best
}

/// The shape's points in mm.
pub fn points(l: &LoopData) -> Vec<[f64; 2]> {
    l.pts
        .chunks_exact(2)
        .map(|c| [c[0] as f64 / S, c[1] as f64 / S])
        .collect()
}

#[cfg(test)]
mod crossing_tests {
    use super::super::*;

    #[test]
    fn crossing_selection_uses_geometry_including_edges_and_open_lines() {
        let r = new_rect([10.0, 10.0], [30.0, 30.0], 0.0, 0);
        assert!(!inside_box(&r, [20.0, 20.0, 40.0, 40.0]));
        assert!(touches_box(&r, [20.0, 20.0, 40.0, 40.0]));
        assert!(touches_box(&r, [15.0, 15.0, 20.0, 20.0]));
        assert!(touches_box(&r, [30.0, 10.0, 40.0, 20.0]));
        assert!(!touches_box(&r, [31.0, 10.0, 40.0, 20.0]));
        let line = new_poly(&[[0.0, 0.0], [100.0, 100.0]], false, 0).unwrap();
        assert!(touches_box(&line, [40.0, 40.0, 60.0, 60.0]));
        assert!(!touches_box(&line, [0.0, 80.0, 20.0, 100.0]));
        let c = new_circle([0.0, 0.0], 10.0, 0);
        assert!(!touches_box(&c, [9.0, 9.0, 11.0, 11.0]));
    }
}
