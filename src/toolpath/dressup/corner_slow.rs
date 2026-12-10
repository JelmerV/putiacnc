//! Corner slowdown path dressup (`OpPath` -> `OpPath`): splits flat cutting runs near sharp turns
//! and lowers their feed where the tool engages deeper into a corner.
use super::super::oppath::{Item, MoveKind, OpPath, Seg};

/// Transforms `path` in-place, slowing every flat cutting run near turns sharper than 35 degrees.
/// No-op when `slow <= 0.0`.
pub(in crate::toolpath) fn apply(path: &mut OpPath, reach: f64, slow: f64) {
    apply_items(&mut path.items, reach, slow);
}

/// Transforms flat `MoveKind::Cut` / `MoveKind::Relief` runs in `items` (skipping tabbed passes bounded by `TabUp`/`TabDown`).
pub(in crate::toolpath) fn apply_items(items: &mut Vec<Item>, reach: f64, slow: f64) {
    if slow <= 0.0 || reach <= 0.0 || items.is_empty() {
        return;
    }
    let is_flat_cut = |item: &Item| matches!(item, Item::Move(seg) if !seg.rapid && matches!(seg.kind, MoveKind::Cut | MoveKind::Relief) && seg.x().is_some() && seg.y().is_some());
    let is_tab_move = |item: &Item| matches!(item, Item::Move(seg) if matches!(seg.kind, MoveKind::TabUp | MoveKind::TabDown));

    let mut out = Vec::with_capacity(items.len());
    let mut i = 0;
    let n = items.len();
    while i < n {
        if !is_flat_cut(&items[i]) {
            out.push(items[i].clone());
            i += 1;
            continue;
        }
        let start = i;
        let first_seg = match items[start] {
            Item::Move(seg) => seg,
            _ => unreachable!(),
        };
        let z0 = first_seg.z();
        let base_feed = first_seg.feed;
        let pass = first_seg.pass;
        let lap = first_seg.lap;
        while i < n {
            let same_run = match items[i] {
                Item::Move(seg) => {
                    !seg.rapid
                        && matches!(seg.kind, MoveKind::Cut | MoveKind::Relief)
                        && seg.x().is_some()
                        && seg.y().is_some()
                        && seg.z() == z0
                        && seg.feed == base_feed
                        && seg.pass == pass
                        && seg.lap == lap
                }
                _ => false,
            };
            if !same_run {
                break;
            }
            i += 1;
        }
        let end = i;
        let len = end - start;
        let adjacent_to_tab =
            (start > 0 && is_tab_move(&items[start - 1])) || (end < n && is_tab_move(&items[end]));
        if len < 3 || adjacent_to_tab {
            out.extend_from_slice(&items[start..end]);
            continue;
        }
        let pts: Vec<[f64; 2]> = items[start..end]
            .iter()
            .map(|it| match it {
                Item::Move(seg) => [seg.x().unwrap(), seg.y().unwrap()],
                _ => unreachable!(),
            })
            .collect();
        let kinds: Vec<MoveKind> = items[start..end]
            .iter()
            .map(|it| match it {
                Item::Move(seg) => seg.kind,
                _ => unreachable!(),
            })
            .collect();
        let closed = pts.first() == pts.last();
        out.push(items[start].clone());
        let slow_feed = (base_feed * slow).max(1.0);
        for (q, is_slow, seg_idx) in slow_moves_indexed(&pts, closed, reach) {
            out.push(Item::Move(Seg::new(
                false,
                [Some(q[0]), Some(q[1]), z0],
                if is_slow { slow_feed } else { base_feed },
                kinds[seg_idx + 1],
                pass,
                lap,
            )));
        }
    }
    *items = out;
}

/// The moves along a path after its first point, each flagged when it should be slow (within `reach` of a turn sharper than 35 degrees)
/// and tagged with its source segment index so `MoveKind::Cut` / `MoveKind::Relief` is preserved.
fn slow_moves_indexed(pts: &[[f64; 2]], closed: bool, reach: f64) -> Vec<([f64; 2], bool, usize)> {
    let n = pts.len();
    let dir = |a: [f64; 2], b: [f64; 2]| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        (dx, dy, l)
    };
    let sharp = |i: usize| -> bool {
        // the turn at vertex i, between the move into it and the move out of it
        let (prev, next) = if closed && (i == 0 || i == n - 1) {
            (n - 2, 1)
        } else if i > 0 && i < n - 1 {
            (i - 1, i + 1)
        } else {
            return false;
        };
        let (ax, ay, al) = dir(pts[prev], pts[if closed && i == 0 { n - 1 } else { i }]);
        let (bx, by, bl) = dir(pts[if closed && i == n - 1 { 0 } else { i }], pts[next]);
        al > 1e-6 && bl > 1e-6 && (ax * bx + ay * by) / (al * bl) < 0.819
    };
    let mut out = Vec::new();
    for s in 0..n - 1 {
        let (a, b) = (pts[s], pts[s + 1]);
        let (dx, dy, l) = dir(a, b);
        if l < 1e-9 {
            continue;
        }
        let at = |d: f64| [a[0] + dx * d / l, a[1] + dy * d / l];
        let head = sharp(s) && s > 0 || (closed && s == 0 && sharp(0));
        let tail = sharp(s + 1);
        let (h, t) = (
            if head { reach.min(l / 2.0) } else { 0.0 },
            if tail { reach.min(l / 2.0) } else { 0.0 },
        );
        if h > 0.0 {
            out.push((at(h), true, s));
        }
        if t > 0.0 {
            if l - t > h + 1e-9 {
                out.push((at(l - t), false, s));
            }
            out.push((b, true, s));
        } else {
            out.push((b, h > 0.0 && l <= h + 1e-9, s));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::super::oppath::PathBuilder;
    use super::*;

    #[test]
    fn path_dressup_splits_sharp_corners_and_preserves_end_point() {
        let mut b = PathBuilder::new(0, [0.0, 0.0, 5.0]);
        b.rapid(Some(0.0), Some(0.0), None, MoveKind::Approach);
        b.feed(None, None, Some(-1.0), 300.0, MoveKind::Plunge);
        b.pn = 1;
        for q in [
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [0.0, 20.0],
            [0.0, 0.0],
        ] {
            b.feed(Some(q[0]), Some(q[1]), Some(-1.0), 1000.0, MoveKind::Cut);
        }
        b.rapid(None, None, Some(5.0), MoveKind::Retract);
        let (mut path, ..) = b.finish();
        let before_len = path.items.len();
        let end = path.end;
        apply(&mut path, 4.5, 0.5);
        assert!(
            path.items.len() > before_len,
            "sharp 90-degree corners must be split"
        );
        assert_eq!(path.end, end);
        assert!(path.items.iter().any(|it| matches!(it, Item::Move(seg) if seg.kind == MoveKind::Cut && (seg.feed - 500.0).abs() < 1e-9)));
    }
}
