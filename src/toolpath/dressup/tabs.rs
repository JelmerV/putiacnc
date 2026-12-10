//! Holding tabs dressup: automatic tab interval computation, manual tab assignment and lifted tab passes.
use super::super::geom::{path_f, point_at};
use super::super::oppath::{MoveKind, PathBuilder};
use super::super::TabMark;
use super::DressupSettings;
use crate::i18n::tr_nf;

/// Computes (and caches in `iv_slot`) evenly spaced holding tab intervals along `pts`, pushing `TabMark`s for the preview.
pub(in crate::toolpath) fn resolve_intervals(
    b: &mut PathBuilder,
    s: &DressupSettings,
    iv_slot: &mut Option<Option<Vec<[f64; 2]>>>,
    pts: &[[f64; 2]],
) -> Option<Vec<[f64; 2]>> {
    if let Some(iv) = iv_slot {
        return iv.clone();
    }
    let mut lp = 0.0;
    for i in 1..pts.len() {
        lp += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
    }
    let len = s.tab_w + s.dia;
    let n = (s.tab_n.round().max(1.0)).min((lp / (2.2 * len)).floor());
    if n < 1.0 {
        *iv_slot = Some(None);
        return None;
    }
    let mut iv = Vec::new();
    for q in 0..(n as usize) {
        let c0 = (q as f64 + 0.5) * lp / n;
        iv.push([c0 - len / 2.0, c0 + len / 2.0]);
    }
    for [a, bpt] in &iv {
        if let Some((mid, dir)) = point_at(pts, (a + bpt) / 2.0) {
            b.marks.push(TabMark { op: b.oi, mid, dir });
        }
    }
    *iv_slot = Some(Some(iv.clone()));
    Some(iv)
}

/// Emits one depth pass at `z` that lifts over each holding tab interval in `iv` (`MoveKind::TabUp` / `TabDown`).
/// Any corner relief follows the body's Z (cut at `ztab` when the corner falls inside a tab).
pub(in crate::toolpath) fn emit_pass(
    b: &mut PathBuilder,
    s: &DressupSettings,
    pts: &[[f64; 2]],
    z: f64,
    iv: &[[f64; 2]],
    reliefs: &[Option<[f64; 2]>],
) {
    let mut cum = vec![0.0];
    for i in 1..pts.len() {
        let l = cum[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]);
        cum.push(l);
    }
    let mut bps: Vec<(f64, bool)> = Vec::new();
    for [a, bpt] in iv {
        bps.push((*a, true));
        bps.push((*bpt, false));
    }
    let (mut bi, mut cur) = (0usize, false);
    b.feed(None, None, Some(s.z0 + z), s.plunge, MoveKind::Plunge);
    for i in 1..pts.len() {
        while bi < bps.len() && bps[bi].0 <= cum[i] + 1e-9 {
            let (pos, t) = bps[bi];
            bi += 1;
            let d = cum[i] - cum[i - 1];
            let u = if d != 0.0 {
                (pos - cum[i - 1]) / d
            } else {
                0.0
            };
            let x = pts[i - 1][0] + (pts[i][0] - pts[i - 1][0]) * u;
            let y = pts[i - 1][1] + (pts[i][1] - pts[i - 1][1]) * u;
            b.feed(
                Some(x),
                Some(y),
                Some(s.z0 + if cur { s.ztab } else { z }),
                s.feed,
                MoveKind::Cut,
            );
            cur = t;
            b.feed(
                None,
                None,
                Some(s.z0 + if cur { s.ztab } else { z }),
                s.plunge,
                if cur {
                    MoveKind::TabUp
                } else {
                    MoveKind::TabDown
                },
            );
        }
        let zh = s.z0 + if cur { s.ztab } else { z };
        b.feed(
            Some(pts[i][0]),
            Some(pts[i][1]),
            Some(zh),
            s.feed,
            MoveKind::Cut,
        );
        if let Some(target) = reliefs.get(i).copied().flatten() {
            let in_wrapped_tab = !cur
                && i + 1 == pts.len()
                && iv.first().is_some_and(|v| v[0] <= 1e-9)
                && iv.last().is_some_and(|v| v[1] >= cum[i] - 1e-9);
            let rz = if in_wrapped_tab {
                let tz = s.z0 + s.ztab;
                b.feed(None, None, Some(tz), s.plunge, MoveKind::TabUp);
                tz
            } else {
                zh
            };
            b.feed(
                Some(target[0]),
                Some(target[1]),
                Some(rz),
                s.feed,
                MoveKind::Relief,
            );
            b.feed(
                Some(pts[i][0]),
                Some(pts[i][1]),
                Some(rz),
                s.feed,
                MoveKind::Relief,
            );
        }
    }
}

/// Manual tabs: put each tab on the closest closed toolpath and turn it into a length interval along that path.
#[allow(clippy::too_many_arguments)] // Generic manual tab placement over strategy job slices
pub(in crate::toolpath) fn assign_manual<T, FPath, FClosed, FSetIv>(
    dia: f64,
    tab_w: f64,
    rev: bool,
    jobs: &mut [T],
    tabs: &[[f64; 2]],
    notes: &mut Vec<String>,
    pre: &str,
    path_of: FPath,
    closed_of: FClosed,
    mut set_iv: FSetIv,
) where
    FPath: Fn(&T) -> &crate::clip::Path,
    FClosed: Fn(&T) -> bool,
    FSetIv: FnMut(&mut T, Option<Vec<[f64; 2]>>),
{
    let polys: Vec<Vec<[f64; 2]>> = jobs
        .iter()
        .map(|j| path_f(path_of(j), rev, closed_of(j)))
        .collect();
    let mut per_job: Vec<Vec<f64>> = vec![vec![]; jobs.len()];
    let mut skipped = 0;
    for t in tabs {
        let mut best: Option<(usize, f64, f64)> = None; // job, distance, position along the path
        for (ji, pts) in polys.iter().enumerate() {
            if !closed_of(&jobs[ji]) {
                continue;
            }
            let mut cum = 0.0;
            for i in 1..pts.len() {
                let (a, b) = (pts[i - 1], pts[i]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy);
                if l > 0.0 {
                    let u = (((t[0] - a[0]) * dx + (t[1] - a[1]) * dy) / (l * l)).clamp(0.0, 1.0);
                    let d = (t[0] - a[0] - u * dx).hypot(t[1] - a[1] - u * dy);
                    if best.is_none_or(|bb| d < bb.1) {
                        best = Some((ji, d, cum + u * l));
                    }
                }
                cum += l;
            }
        }
        match best {
            Some((ji, d, s)) if d <= dia + 1.0 => per_job[ji].push(s),
            _ => skipped += 1,
        }
    }
    for (ji, ss) in per_job.into_iter().enumerate() {
        if ss.is_empty() {
            set_iv(&mut jobs[ji], None);
            continue;
        }
        let pts = &polys[ji];
        let lp: f64 = (1..pts.len())
            .map(|i| (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]))
            .sum();
        let len = (tab_w + dia).min(lp * 0.9);
        let mut iv: Vec<[f64; 2]> = Vec::new();
        for s in ss {
            let (a, b) = (s - len / 2.0, s + len / 2.0);
            if a < 0.0 {
                iv.push([0.0, b]);
                iv.push([lp + a, lp]);
            } else if b > lp {
                iv.push([a, lp]);
                iv.push([0.0, b - lp]);
            } else {
                iv.push([a, b]);
            }
        }
        iv.sort_by(|p, q| p[0].partial_cmp(&q[0]).unwrap());
        let mut merged: Vec<[f64; 2]> = Vec::new();
        for v in iv {
            match merged.last_mut() {
                Some(m) if v[0] <= m[1] => m[1] = m[1].max(v[1]),
                _ => merged.push(v),
            }
        }
        set_iv(&mut jobs[ji], Some(merged));
    }
    if skipped > 0 {
        notes.push(tr_nf(
            skipped as u64,
            "{pre}{n} manual tab is not on the outline, skipped.",
            "{pre}{n} manual tabs are not on the outline, skipped.",
            &[("pre", &pre)],
        ));
    }
}
