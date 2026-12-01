//! Job construction, ordering, cut execution (lead, helix, ramp, plunge, linking, tabs, corner slowdown, trochoids) and finishing passes.
use crate::clip::{self, Path};
use crate::i18n::tr_nf;
use crate::model::*;
use super::geom::{clean_paths, component_of, dist2, group_by_component, inside_eo, narrowest_width, nearest_on_ring, nearest_order, off, off_raw, path_f, point_at, ring_from, start_mid_edge, S};
use super::oppath::{MoveKind, PathBuilder};
use super::{num, to_fixed, tool_label, TabMark};

/// `gen` is the generation of a pocket ring: 0 for the rings next to the walls, 1 for the rings inside those, and so on.
#[derive(Clone)]
pub(super) struct Job {
    pub(super) p: Path, pub(super) closed: bool, pub(super) pocket: bool, pub(super) gen: usize, pub(super) iv: Option<Option<Vec<[f64; 2]>>>,
    /// Trochoidal clearing: this ring is cut as a string of loops. `skin`: the last, plain ring along the walls. `entry`: a ring with no cleared
    /// ring beside it, so it is entered like the first ring of a pocket.
    pub(super) troch: bool, pub(super) skin: bool, pub(super) entry: bool,
}

#[derive(Clone)]
pub(super) struct OpCtx {
    pub(super) kind: &'static str, pub(super) dia: f64, pub(super) so: f64, pub(super) plunge: f64, pub(super) feed: f64, pub(super) ramp: bool, pub(super) rev: bool,
    /// Helical entry: the circle's diameter (% of the tool) and the steepest angle (degrees).
    pub(super) helix: Option<(f64, f64)>,
    /// Adaptive clearing: the inner rings of a pocket have their corners rounded.
    pub(super) adapt: bool,
    pub(super) z0: f64, pub(super) sz: f64, pub(super) zs: Vec<f64>,
    pub(super) tabs_on: bool, pub(super) ztab: f64, pub(super) tab_w: f64, pub(super) tab_n: f64,
    /// Lead-in / lead-out arc radius in mm (0 = none).
    pub(super) lead: f64,
    /// Feed in tight corners, as a fraction of the normal feed (0 = no slowing).
    pub(super) slow: f64,
    /// Trochoidal clearing: loop radius and how far each loop moves on, mm.
    pub(super) troch: Option<(f64, f64)>,
}

pub(super) fn mk_jobs(c: &OpCtx, region: &[Path], closed: &[Path], open: &[Path], rm: f64) -> Vec<Job> {
    let mut jb = Vec::new();
    let r = rm * S;
    match c.kind {
        "online" => {
            for p in closed { jb.push(Job { p: p.clone(), closed: true, pocket: false, gen: 0, iv: None, troch: false, skin: false, entry: false }); }
            for p in open { jb.push(Job { p: p.clone(), closed: false, pocket: false, gen: 0, iv: None, troch: false, skin: false, entry: false }); }
        }
        "pocket" => {
            let st2 = c.dia * c.so / 100.0 * S;
            let mut cur = off_raw(region, -r);
            // trochoidal: the ring along the wall is where the tool is buried in the full width of the slot, so that ring is cut as loops (moved in
            // by the loop radius so the loops just reach the wall); the rings inside it are plain, as they only take a light stepover. A plain ring
            // along the wall goes last, for the scallops the loops leave and the corners. A pocket too narrow for the loops is cut with plain rings.
            if let Some((rl, _)) = c.troch {
                let first = off_raw(&cur, -rl * S);
                if !first.is_empty() {
                    for p in clean_paths(&cur) { jb.push(Job { p, closed: true, pocket: true, gen: 0, iv: None, troch: false, skin: true, entry: false }); }
                    for p in clean_paths(&first) { jb.push(Job { p, closed: true, pocket: true, gen: 1, iv: None, troch: true, skin: false, entry: true }); }
                    let mut ring = off_raw(&first, -st2);
                    let mut gen = 2usize;
                    while !ring.is_empty() && gen < 500 {
                        let q = clean_paths(&ring);
                        if q.is_empty() { break; }
                        for p in q { jb.push(Job { p, closed: true, pocket: true, gen, iv: None, troch: false, skin: false, entry: false }); }
                        gen += 1;
                        ring = off_raw(&ring, -st2);
                    }
                    return jb;
                }
            }
            for gen in 0..500 {
                if cur.is_empty() { break; }
                // adaptive: the rings inside the first round their corners (out, then back in, with round joins on the way in), so the tool
                // does not meet a sudden wedge of material where a ring turns sharply; the ring is never moved by more than a little
                let shown = if c.adapt && gen > 0 {
                    let k = (c.dia * S * 0.25).min(st2 * 4.0);
                    let opened = off_raw(&off_raw(&cur, -k), k);
                    // a part too thin to survive the rounding (a narrow finger of the pocket) keeps its own ring, so nothing is left uncut:
                    // the corners' slivers are within 0.42 k of the rounded outline, anything farther out is such a part
                    let grown = off_raw(&opened, 0.5 * k);
                    let mut all = opened;
                    all.extend(clip::boolean(clip::BoolKind::Difference, &clip::simplify_even_odd(&cur), &grown));
                    all
                } else { cur.clone() };
                let q = clean_paths(if shown.is_empty() { &cur } else { &shown });
                if q.is_empty() { break; }
                for p in q { jb.push(Job { p, closed: true, pocket: true, gen, iv: None, troch: false, skin: false, entry: false }); }
                cur = off_raw(&cur, -st2);
            }
        }
        _ => {
            let mut q = off(region, if c.kind == "outside" { r } else { -r });
            // Holes first, then ascending size, so a part is never freed before its holes are cut.
            q.sort_by(|a, b| {
                let (aa, ab) = (clip::area(a), clip::area(b));
                let (ka, kb) = (if aa < 0.0 { 0 } else { 1 }, if ab < 0.0 { 0 } else { 1 });
                ka.cmp(&kb).then(aa.abs().partial_cmp(&ab.abs()).unwrap_or(std::cmp::Ordering::Equal))
            });
            if c.kind == "inside" {
                q.sort_by(|a, b| clip::area(a).abs().partial_cmp(&clip::area(b).abs()).unwrap_or(std::cmp::Ordering::Equal));
            }
            for p in q { jb.push(Job { p, closed: true, pocket: false, gen: 0, iv: None, troch: false, skin: false, entry: false }); }
        }
    }
    jb
}

/// Where a job's cutting starts (mm): the first point of its path, or the last when the path is cut the other way round.
fn entry(j: &Job, rev: bool) -> [f64; 2] {
    let q = if rev && j.closed { j.p.last() } else { j.p.first() };
    q.map(|q| [q[0] as f64 / S, q[1] as f64 / S]).unwrap_or([0.0, 0.0])
}


/// Cuts the jobs of one operation. The order keeps the tool's travel short: a pocket goes region by region (each depth pass
/// starts at the region nearest to where the tool is), and profiles go nearest first, but never before something inside them (holes and
/// parts inside another part are cut before the part around them).
/// A pocket cuts each depth pass over all its rings; the other kinds cut all depths of one job, then the next.
/// The depths the finishing pass of the walls goes to, from the depths of the passes before it (`zs`, below the top, the last one the
/// bottom), the tool's cut length (`flute`, 0 = unknown) and what the operation asks (`want`, `OpParams::f_pass`). The second value is
/// true when a step was made shallower than asked because the flutes do not reach that deep.
/// - `None`: the whole depth at once when the cut length is known and reaches it, else the depths of the passes before.
/// - `Some(0)`: the whole depth at once; `Some(v)`: even steps of at most `v`. Never deeper than the cut length, when it is known.
pub fn finish_depths(zs: &[f64], flute: f64, want: Option<f64>) -> (Vec<f64>, bool) {
    let Some(&bottom) = zs.last() else { return (vec![], false) };
    let depth = -bottom;
    let step = match want {
        None => return (if flute > 0.0 && depth <= flute + 1e-9 { vec![bottom] } else { zs.to_vec() }, false),
        Some(v) if v > 1e-6 => v,
        Some(_) => depth,
    };
    let limited = flute > 0.0 && step > flute + 1e-9 && depth > flute + 1e-9;
    let step = if flute > 0.0 { step.min(flute) } else { step };
    if depth <= step + 1e-9 { return (vec![bottom], limited); }
    let n = (depth / step - 1e-9).ceil().max(1.0) as usize;
    ((1..=n).map(|i| if i == n { bottom } else { bottom * i as f64 / n as f64 }).collect(), limited)
}

/// The finishing pass of walls the depth passes left stock on, at the depths `fz` (`finish_depths`): each step only takes the thin stock
/// off, so it can go deeper than the passes before it. `own`: the operation chose its steps (the comment counts them).
pub(super) fn finish_pass(b: &mut PathBuilder, c: &OpCtx, fin: &mut [Job], region: &[Path], fz: &[f64], own: bool, k: usize) {
    if fin.is_empty() || fz.is_empty() { return; }
    b.op_comment(format!("Operation {}: finishing pass to size{}", k + 1, if fz.len() == 1 { ", full depth".to_string() } else if own { format!(", {} steps", fz.len()) } else { String::new() }));
    let guard: Vec<Path> = fin.iter().filter(|j| !j.pocket || j.gen == 0).map(|j| j.p.clone()).collect();
    run_jobs(b, c, fin, region, fz, &guard);
}

/// The order in which one piece of a pocket's rings are cut: each ring right after the one next to it on the outside (its parent, the ring it
/// starts beside), so the tool can step on to it at depth. A ring always comes after its parent, which is all the plunging into the
/// parent's slot needs.
fn ring_order(jobs: &[Job], all: &[usize], rev: bool) -> Vec<usize> {
    // the plain ring along the walls (trochoidal clearing) comes last
    let skin: Vec<usize> = all.iter().copied().filter(|&i| jobs[i].skin).collect();
    let group: Vec<usize> = all.iter().copied().filter(|&i| !jobs[i].skin).collect();
    let group = &group[..];
    let n = group.len();
    let starts: Vec<[f64; 2]> = group.iter().map(|&i| entry(&jobs[i], rev)).collect();
    let paths: Vec<Vec<[f64; 2]>> = group.iter().map(|&i| path_f(&jobs[i].p, false, true)).collect();
    let near = |k: usize, from: [f64; 2]| if paths[k].len() > 1 { nearest_on_ring(&paths[k], from).2 } else { f64::INFINITY };
    let mut parent: Vec<Option<usize>> = vec![None; n];
    for j in 0..n {
        let g = jobs[group[j]].gen;
        let best = |cands: &mut dyn Iterator<Item = usize>| cands.map(|k| (k, near(k, starts[j]))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k);
        parent[j] = best(&mut (0..j).filter(|&k| jobs[group[k]].gen + 1 == g)).or_else(|| best(&mut (0..j).filter(|&k| jobs[group[k]].gen < g)));
    }
    let mut kids: Vec<Vec<usize>> = vec![vec![]; n];
    let mut order = Vec::with_capacity(n);
    for j in 0..n { if let Some(k) = parent[j] { kids[k].push(j); } }
    let mut stack: Vec<usize> = (0..n).rev().filter(|&j| parent[j].is_none()).collect();
    while let Some(j) = stack.pop() {
        order.push(group[j]);
        for &k in kids[j].iter().rev() { stack.push(k); }
    }
    order.extend(skin);
    order
}

pub(super) fn run_jobs(b: &mut PathBuilder, c: &OpCtx, jobs: &mut [Job], region: &[Path], zs: &[f64], guard: &[Path]) {
    if c.kind == "pocket" {
        let groups = if jobs.len() > 1 {
            let starts: Vec<[f64; 2]> = jobs.iter().map(|j| entry(j, c.rev)).collect();
            group_by_component(&component_of(region, &starts))
        } else { vec![(0..jobs.len()).collect()] };
        // the first ring cut in a piece has no cleared ring beside it, whatever its generation
        if !jobs.iter().any(|j| j.skin) { for g in &groups { if let Some(&f) = g.first() { jobs[f].gen = 0; } } }
        // the helical entry's room: inside the outermost rings, outside the rings around islands
        let g0: Vec<Path> = jobs.iter().filter(|j| j.gen == 0).map(|j| j.p.clone()).collect();
        let guard = &g0[..];
        let orders: Vec<Vec<usize>> = groups.iter().map(|g| if g.len() > 1 && g.len() <= 2000 { ring_order(jobs, g, c.rev) } else { g.clone() }).collect();
        for &z in zs {
            let order: Vec<usize> = if groups.len() > 1 {
                let gs: Vec<[f64; 2]> = groups.iter().map(|g| entry(&jobs[g[0]], c.rev)).collect();
                nearest_order(&gs, [b.cur[0], b.cur[1]])
            } else { (0..groups.len()).collect() };
            b.link_ok = true;
            for gi in order { for &ji in &orders[gi] { cut(b, c, &mut jobs[ji], &[z], guard); } }
            b.link_ok = false;
            if b.last_ring.take().is_some() { b.rapid(None, None, Some(c.sz), MoveKind::Retract); }
        }
        return;
    }
    // inside-before-outside: job i must wait for every other job whose start lies within it (only for profiles; a line has no inside)
    let n = jobs.len();
    if !(2..=600).contains(&n) || c.kind == "online" || c.kind == "drill" {
        for j in jobs.iter_mut() { cut(b, c, j, zs, guard); }
        return;
    }
    let starts: Vec<[f64; 2]> = jobs.iter().map(|j| entry(j, c.rev)).collect();
    let mut waits_for: Vec<Vec<usize>> = vec![vec![]; n];
    for i in 0..n {
        if !jobs[i].closed { continue; }
        for k in 0..n {
            if k != i && inside_eo(std::slice::from_ref(&jobs[i].p), starts[k][0], starts[k][1]) { waits_for[i].push(k); }
        }
    }
    let mut done = vec![false; n];
    for _ in 0..n {
        let at = [b.cur[0], b.cur[1]];
        let pick = (0..n).filter(|&i| !done[i] && waits_for[i].iter().all(|&k| done[k]))
            .min_by(|&a, &b| dist2(starts[a], at).partial_cmp(&dist2(starts[b], at)).unwrap_or(std::cmp::Ordering::Equal))
            // two paths that contain each other's start (overlapping shapes): the plain order breaks the tie
            .or_else(|| (0..n).find(|&i| !done[i]));
        let Some(i) = pick else { break };
        done[i] = true;
        cut(b, c, &mut jobs[i], zs, guard);
    }
}


fn tab_iv(b: &mut PathBuilder, c: &OpCtx, job: &mut Job, pts: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    if let Some(iv) = &job.iv { return iv.clone(); }
    let mut lp = 0.0;
    for i in 1..pts.len() { lp += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); }
    let len = c.tab_w + c.dia;
    let n = (c.tab_n.round().max(1.0)).min((lp / (2.2 * len)).floor());
    if n < 1.0 { job.iv = Some(None); return None; }
    let mut iv = Vec::new();
    for q in 0..(n as usize) { let c0 = (q as f64 + 0.5) * lp / n; iv.push([c0 - len / 2.0, c0 + len / 2.0]); }
    for [a, bpt] in &iv { if let Some((mid, dir)) = point_at(pts, (a + bpt) / 2.0) { b.marks.push(TabMark { op: b.oi, mid, dir }); } }
    job.iv = Some(Some(iv.clone()));
    Some(iv)
}


fn tab_pass(b: &mut PathBuilder, c: &OpCtx, pts: &[[f64; 2]], z: f64, iv: &[[f64; 2]]) {
    let mut cum = vec![0.0];
    for i in 1..pts.len() { let l = cum[i - 1] + (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); cum.push(l); }
    let mut bps: Vec<(f64, bool)> = Vec::new();
    for [a, bpt] in iv { bps.push((*a, true)); bps.push((*bpt, false)); }
    let (mut bi, mut cur) = (0usize, false);
    b.feed(None, None, Some(c.z0 + z), c.plunge, MoveKind::Plunge);
    for i in 1..pts.len() {
        while bi < bps.len() && bps[bi].0 <= cum[i] + 1e-9 {
            let (s, t) = bps[bi]; bi += 1;
            let d = cum[i] - cum[i - 1];
            let u = if d != 0.0 { (s - cum[i - 1]) / d } else { 0.0 };
            let x = pts[i - 1][0] + (pts[i][0] - pts[i - 1][0]) * u;
            let y = pts[i - 1][1] + (pts[i][1] - pts[i - 1][1]) * u;
            b.feed(Some(x), Some(y), Some(c.z0 + if cur { c.ztab } else { z }), c.feed, MoveKind::Cut);
            cur = t;
            b.feed(None, None, Some(c.z0 + if cur { c.ztab } else { z }), c.plunge, if cur { MoveKind::TabUp } else { MoveKind::TabDown });
        }
        b.feed(Some(pts[i][0]), Some(pts[i][1]), Some(c.z0 + if cur { c.ztab } else { z }), c.feed, MoveKind::Cut);
    }
}

/// Manual tabs: put each tab on the closest closed toolpath and turn it into a length interval along that path.
pub(super) fn assign_manual_tabs(c: &OpCtx, jobs: &mut [Job], tabs: &[[f64; 2]], notes: &mut Vec<String>, pre: &str) {
    let polys: Vec<Vec<[f64; 2]>> = jobs.iter().map(|j| path_f(&j.p, c.rev, j.closed)).collect();
    let mut per_job: Vec<Vec<f64>> = vec![vec![]; jobs.len()];
    let mut skipped = 0;
    for t in tabs {
        let mut best: Option<(usize, f64, f64)> = None; // job, distance, position along the path
        for (ji, pts) in polys.iter().enumerate() {
            if !jobs[ji].closed { continue; }
            let mut cum = 0.0;
            for i in 1..pts.len() {
                let (a, b) = (pts[i - 1], pts[i]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l = dx.hypot(dy);
                if l > 0.0 {
                    let u = (((t[0] - a[0]) * dx + (t[1] - a[1]) * dy) / (l * l)).clamp(0.0, 1.0);
                    let d = (t[0] - a[0] - u * dx).hypot(t[1] - a[1] - u * dy);
                    if best.is_none_or(|bb| d < bb.1) { best = Some((ji, d, cum + u * l)); }
                }
                cum += l;
            }
        }
        match best { Some((ji, d, s)) if d <= c.dia + 1.0 => per_job[ji].push(s), _ => skipped += 1 }
    }
    for (ji, ss) in per_job.into_iter().enumerate() {
        if ss.is_empty() { jobs[ji].iv = Some(None); continue; }
        let pts = &polys[ji];
        let lp: f64 = (1..pts.len()).map(|i| (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1])).sum();
        let len = (c.tab_w + c.dia).min(lp * 0.9);
        let mut iv: Vec<[f64; 2]> = Vec::new();
        for s in ss {
            let (a, b) = (s - len / 2.0, s + len / 2.0);
            if a < 0.0 { iv.push([0.0, b]); iv.push([lp + a, lp]); }
            else if b > lp { iv.push([a, lp]); iv.push([0.0, b - lp]); }
            else { iv.push([a, b]); }
        }
        iv.sort_by(|p, q| p[0].partial_cmp(&q[0]).unwrap());
        let mut merged: Vec<[f64; 2]> = Vec::new();
        for v in iv { match merged.last_mut() { Some(m) if v[0] <= m[1] => m[1] = m[1].max(v[1]), _ => merged.push(v) } }
        jobs[ji].iv = Some(Some(merged));
    }
    if skipped > 0 { notes.push(tr_nf(skipped as u64, "{pre}{n} manual tab is not on the outline, skipped.", "{pre}{n} manual tabs are not on the outline, skipped.", &[("pre", &pre)])); }
}


/// A helix to enter a closed toolpath: a circle the tool centre follows, on the waste side and touching the path at its start, so the
/// spiral ends where the cut goes on. `guard` and `waste_inside` say where the tool centre may be, as for `make_lead`. The radius shrinks
/// until the circle fits; None if even `r_min` does not.
struct Helix { c: [f64; 2], r: f64, th0: f64, sign: f64 }

fn make_helix(pts: &[[f64; 2]], guard: &[Path], waste_inside: bool, r_max: f64, r_min: f64) -> Option<Helix> {
    let p0 = pts[0];
    let t = pts.iter().skip(1).find_map(|q| { let (dx, dy) = (q[0] - p0[0], q[1] - p0[1]); let l = dx.hypot(dy); (l > 1e-6).then(|| [dx / l, dy / l]) })?;
    let ok = |q: [f64; 2]| inside_eo(guard, q[0], q[1]) == waste_inside;
    let l = [-t[1], t[0]];
    let n = if ok([p0[0] + l[0] * 0.2, p0[1] + l[1] * 0.2]) { l } else if ok([p0[0] - l[0] * 0.2, p0[1] - l[1] * 0.2]) { [-l[0], -l[1]] } else { return None };
    let mut r = r_max;
    while r >= r_min {
        // straight in from the path, or tilted away from it, for a start at a corner of the shape
        for deg in [0.0f64, 30.0, -30.0, 50.0, -50.0, 70.0, -70.0] {
            let (sn, cs) = deg.to_radians().sin_cos();
            let d = [n[0] * cs - n[1] * sn, n[0] * sn + n[1] * cs];
            let c = [p0[0] + d[0] * r, p0[1] + d[1] * r];
            // the circle passes through the start of the path, where the join is not judged, as in make_lead
            let fits = ok(c) && (0..32).all(|i| {
                let a = std::f64::consts::TAU * i as f64 / 32.0;
                let q = [c[0] + r * a.cos(), c[1] + r * a.sin()];
                (q[0] - p0[0]).hypot(q[1] - p0[1]) <= 0.3 || ok(q)
            });
            if fits {
                let rv = [p0[0] - c[0], p0[1] - c[1]];
                // turn the way the path goes on from the start
                let sign = if rv[0] * t[1] - rv[1] * t[0] > 0.0 { 1.0 } else { -1.0 };
                return Some(Helix { c, r, th0: rv[1].atan2(rv[0]), sign });
            }
        }
        r /= 2.0;
    }
    None
}

/// Points per turn of a circle of radius `r` mm, so the chords stay within 0.01 mm of it.
fn helix_steps(r: f64) -> usize { ((std::f64::consts::TAU / (2.0 * (1.0 - 0.01 / r.max(0.02)).clamp(-1.0, 1.0).acos()).clamp(0.1, 0.5)).ceil() as usize).max(12) }

/// A tangent arc to enter the cut and one to leave it, on the waste side of the toolpath.
struct Lead { s: [f64; 2], arc_in: Vec<[f64; 2]>, arc_out: Vec<[f64; 2]> }

/// `guard` is the set of toolpath outlines of the operation: the tool centre is on the waste side of them
/// where the even-odd test gives `waste_inside`. The radius shrinks until the arcs fit; None if even a small one does not.
fn make_lead(pts: &[[f64; 2]], guard: &[Path], waste_inside: bool, r_max: f64) -> Option<Lead> {
    let n = pts.len();
    if n < 4 { return None; }
    let p0 = pts[0];
    let dir = |a: [f64; 2], b: [f64; 2]| -> Option<[f64; 2]> {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        if l < 1e-6 { None } else { Some([dx / l, dy / l]) }
    };
    let mut t_out = (1..n).find_map(|i| dir(p0, pts[i]))?;
    let mut t_in = (0..n - 1).rev().find_map(|i| dir(pts[i], p0))?;
    // on a smooth curve (a polygon with short edges) both arcs follow the true tangent; at a real corner each follows its own edge
    if t_in[0] * t_out[0] + t_in[1] * t_out[1] > 0.9 {
        let m = [t_in[0] + t_out[0], t_in[1] + t_out[1]];
        let l = m[0].hypot(m[1]);
        t_out = [m[0] / l, m[1] / l];
        t_in = t_out;
    }
    let ok = |q: [f64; 2]| inside_eo(guard, q[0], q[1]) == waste_inside;
    // the normal that points into the waste
    let side = |t: [f64; 2]| -> [f64; 2] {
        let l = [-t[1], t[0]];
        if ok([p0[0] + l[0] * 0.2, p0[1] + l[1] * 0.2]) { l } else { [-l[0], -l[1]] }
    };
    let (n_in, n_out) = (side(t_out), side(t_in));
    let mut r = r_max;
    while r >= 0.3 {
        let c_in = [p0[0] + n_in[0] * r, p0[1] + n_in[1] * r];
        let c_out = [p0[0] + n_out[0] * r, p0[1] + n_out[1] * r];
        let steps = 12;
        let mut arc_in = Vec::new();
        let mut arc_out = Vec::new();
        for i in 0..=steps {
            let a = std::f64::consts::FRAC_PI_2 * i as f64 / steps as f64;
            let (ca, sa) = (a.cos(), a.sin());
            arc_in.push([c_in[0] - t_out[0] * r * ca - n_in[0] * r * sa, c_in[1] - t_out[1] * r * ca - n_in[1] * r * sa]);
            arc_out.push([c_out[0] - n_out[0] * r * ca + t_in[0] * r * sa, c_out[1] - n_out[1] * r * ca + t_in[1] * r * sa]);
        }
        let (s, e) = (arc_in[0], arc_out[steps]);
        // right at the join the arcs hug the outline, within the polygon's own error, so those points are not judged
        let far = |q: &[f64; 2]| (q[0] - p0[0]).hypot(q[1] - p0[1]) > 0.3;
        let fits = arc_in[..steps].iter().chain(arc_out[1..].iter()).filter(|q| far(q)).all(|&q| ok(q))
            && (1..4).all(|i| { let u = i as f64 / 4.0; ok([e[0] + (s[0] - e[0]) * u, e[1] + (s[1] - e[1]) * u]) });
        if fits {
            arc_out.remove(0);
            arc_in.remove(0);
            return Some(Lead { s, arc_in, arc_out });
        }
        r /= 2.0;
    }
    None
}


/// The start points placed on the closed shapes of operation `op` (mm).
pub(super) fn start_points(data: &ProjectData, op: i64) -> Vec<[f64; 2]> {
    data.loops.iter().filter(|l| l.uses_operation(op)).filter_map(|l| l.start.and_then(|f| crate::shapes::point_at_fraction(l, f))).collect()
}

/// Each closed profile ring nearest to a start point (within `reach` mm of it) begins at the point of its path nearest to that start, in the
/// direction it is cut (`rev`: the path is cut backwards, so the start goes last). A ring keeps the start nearest to it.
pub(super) fn apply_starts(jobs: &mut [Job], starts: &[[f64; 2]], reach: f64, rev: bool) {
    if starts.is_empty() { return; }
    let mut best: Vec<Option<([f64; 2], f64)>> = vec![None; jobs.len()];
    for &s in starts {
        let mut pick: Option<(usize, f64)> = None;
        for (j, job) in jobs.iter().enumerate() {
            if !job.closed || job.pocket || job.p.len() < 3 { continue; }
            let (_, _, d) = nearest_on_ring(&path_f(&job.p, false, true), s);
            if d <= reach && pick.is_none_or(|(_, b)| d < b) { pick = Some((j, d)); }
        }
        if let Some((j, d)) = pick { if best[j].is_none_or(|(_, b)| d < b) { best[j] = Some((s, d)); } }
    }
    for (job, b) in jobs.iter_mut().zip(best) {
        let Some((s, _)) = b else { continue };
        let (q, seg, _) = nearest_on_ring(&path_f(&job.p, false, true), s);
        job.p = path_from(&job.p, seg, q, rev);
    }
}

/// A closed path (no repeated last point) made to begin at `q`, a point on its edge `seg` (from point `seg` to the next): `q` is put in as
/// a point unless it is one already. With `rev` the path is cut backwards from its last point, so `q` goes last instead.
fn path_from(p: &Path, seg: usize, q: [f64; 2], rev: bool) -> Path {
    let n = p.len();
    let qi = [(q[0] * S).round() as i64, (q[1] * S).round() as i64];
    let near = |a: clip::Pt| (a[0] - qi[0]).abs() <= 1 && (a[1] - qi[1]).abs() <= 1;
    let (a, b) = (seg % n, (seg + 1) % n);
    let mut v: Path = Vec::with_capacity(n + 1);
    if near(p[a]) || near(p[b]) {
        let from = if near(p[a]) { a } else { b };
        for k in 0..n { v.push(p[(from + k) % n]); }
    } else {
        v.push(qi);
        for k in 1..=n { v.push(p[(a + k) % n]); }
    }
    if rev { v.rotate_left(1); }
    v
}


/// A run of cutting moves along `pts` at depth `z`. With the corner slowdown on, the moves just before and after a sharp turn go at a lower
/// feed: the tool is buried deeper in the material there than along a straight edge.
fn flat_run(b: &mut PathBuilder, c: &OpCtx, pts: &[[f64; 2]], closed: bool, z: f64, loops: bool) {
    if let (true, Some((rl, adv))) = (loops, c.troch) {
        let t = trochoid(pts, rl, adv);
        // the emitter computes the trochoidal arc-fitting ranges from contiguous MoveKind::Loop runs
        for q in &t { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), c.feed, MoveKind::Loop); }
        return;
    }
    let Some(&first) = pts.first() else { return };
    b.feed(Some(first[0]), Some(first[1]), Some(c.z0 + z), c.feed, MoveKind::Cut);
    if c.slow <= 0.0 || pts.len() < 3 {
        for q in &pts[1..] { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), c.feed, MoveKind::Cut); }
        return;
    }
    for (q, slow) in slow_moves(pts, closed, c.dia * 0.75) { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), if slow { (c.feed * c.slow).max(1.0) } else { c.feed }, MoveKind::Cut); }
}

/// A closed path (last point = first) walked as a string of circles: the tool goes once round a circle of radius `rl` centred on the path, steps
/// on along the path by `adv`, and goes round again, so it stays within `rl` of the path and meets only a thin sliver of material at a time.
/// The circles are written with plenty of points, so that the arc fitting turns each into G2/G3 arcs.
fn trochoid(pts: &[[f64; 2]], rl: f64, adv: f64) -> Vec<[f64; 2]> {
    let mut cum = vec![0.0];
    for w in pts.windows(2) { cum.push(cum.last().unwrap() + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])); }
    let total = *cum.last().unwrap();
    if pts.len() < 3 || total < 1e-6 || adv < 1e-6 { return pts.to_vec(); }
    // the point at an arc length along the path, and the direction of travel there
    let at = |s: f64| -> ([f64; 2], [f64; 2]) {
        let s = s.rem_euclid(total);
        let i = cum.partition_point(|&c| c <= s).saturating_sub(1).min(pts.len() - 2);
        let (a, b) = (pts[i], pts[i + 1]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12);
        let t = (s - cum[i]) / l;
        ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], [(b[0] - a[0]) / l, (b[1] - a[1]) / l])
    };
    let n = (total / adv).ceil().max(1.0) as usize;
    let a = total / n as f64;
    const M: usize = 24;
    let mut out = vec![pts[0]];
    for k in 0..n {
        let (c, t) = at(k as f64 * a);
        // start on the right of the path, go round counter-clockwise (forward first)
        let e1 = [t[1], -t[0]];
        for j in 0..=M {
            let th = std::f64::consts::TAU * j as f64 / M as f64;
            out.push([c[0] + rl * (th.cos() * e1[0] + th.sin() * t[0]), c[1] + rl * (th.cos() * e1[1] + th.sin() * t[1])]);
        }
    }
    // back to where the first circle began, so that the ring ends where it started
    let (c, t) = at(0.0);
    out.push([c[0] + rl * t[1], c[1] - rl * t[0]]);
    out
}

/// The moves along a path after its first point, each flagged when it should be slow: those within `reach` of a turn sharper than 35 degrees.
fn slow_moves(pts: &[[f64; 2]], closed: bool, reach: f64) -> Vec<([f64; 2], bool)> {
    let n = pts.len();
    let dir = |a: [f64; 2], b: [f64; 2]| { let (dx, dy) = (b[0] - a[0], b[1] - a[1]); let l = dx.hypot(dy); (dx, dy, l) };
    let sharp = |i: usize| -> bool {
        // the turn at vertex i, between the move into it and the move out of it
        let (prev, next) = if closed && (i == 0 || i == n - 1) { (n - 2, 1) } else if i > 0 && i < n - 1 { (i - 1, i + 1) } else { return false };
        let (ax, ay, al) = dir(pts[prev], pts[if closed && i == 0 { n - 1 } else { i }]);
        let (bx, by, bl) = dir(pts[if closed && i == n - 1 { 0 } else { i }], pts[next]);
        al > 1e-6 && bl > 1e-6 && (ax * bx + ay * by) / (al * bl) < 0.819
    };
    let mut out = Vec::new();
    for s in 0..n - 1 {
        let (a, b) = (pts[s], pts[s + 1]);
        let (dx, dy, l) = dir(a, b);
        if l < 1e-9 { continue; }
        let at = |d: f64| [a[0] + dx * d / l, a[1] + dy * d / l];
        let head = sharp(s) && s > 0 || (closed && s == 0 && sharp(0));
        let tail = sharp(s + 1);
        let (h, t) = (if head { reach.min(l / 2.0) } else { 0.0 }, if tail { reach.min(l / 2.0) } else { 0.0 });
        if h > 0.0 { out.push((at(h), true)); }
        if t > 0.0 { if l - t > h + 1e-9 { out.push((at(l - t), false)); } out.push((b, true)); } else { out.push((b, h > 0.0 && l <= h + 1e-9)); }
    }
    out
}

pub(super) fn cut(b: &mut PathBuilder, c: &OpCtx, job: &mut Job, zl: &[f64], guard: &[Path]) {
    let mut pts = path_f(&job.p, c.rev, job.closed);
    let lead = if c.lead > 0.0 && job.closed && !job.pocket {
        let l = make_lead(&pts, guard, c.kind == "inside", c.lead);
        if l.is_none() { b.lead_skipped += 1; }
        l
    } else { None };
    // helical entry: a spiral down beside the start of the path (the first ring of a pocket, or a profile). A circle cannot touch a corner of
    // the shape from inside it, so when the start of the path is a corner the path is cut from the middle of its longest edge instead
    let helix = match c.helix {
        Some((pct, _)) if lead.is_none() && job.closed && pts.len() > 3 && if job.pocket { (job.gen == 0 || job.entry) && c.kind == "pocket" } else { matches!(c.kind, "outside" | "inside") } => {
            // (for a pocket the guard is its outermost rings, outside and around islands: the tool centre is inside them)
            let (g, waste_inside) = (guard.to_vec(), job.pocket || c.kind == "inside");
            let (r_max, r_min) = (c.dia * pct / 200.0, (0.1 * c.dia).max(0.3));
            let mut h = make_helix(&pts, &g, waste_inside, r_max, r_min);
            if h.is_none() {
                let moved = start_mid_edge(&pts);
                if let Some(h2) = make_helix(&moved, &g, waste_inside, r_max, r_min) { pts = moved; h = Some(h2); }
            }
            if h.is_none() { b.helix_skipped += 1; }
            h
        }
        _ => None,
    };
    // a pocket ring that starts beside the ring just cut at this depth is reached by a feed move through the slot that ring left, at
    // depth: no climb to the safe height, no new plunge. The ring then starts where the tool arrives, the nearest point of its path.
    let mut linked = false;
    if b.link_ok && job.pocket && job.gen > 0 && !job.entry && lead.is_none() && helix.is_none() && !c.tabs_on && zl.len() == 1 && pts.len() > 3 && (!c.ramp || c.so <= 45.0) {
        if let Some((lz, lp)) = &b.last_ring {
            let here = [b.cur[0], b.cur[1]];
            let (q, seg, d) = nearest_on_ring(&pts, here);
            let chip = c.dia * c.so / 100.0 * 1.25 + 0.05;
            let n = ((d / 0.4).ceil() as usize).max(1);
            let ok = *lz == zl[0] && (b.cur[2] - (c.z0 + zl[0])).abs() < 1e-9 && d <= 2.0 * chip
                && (0..=n).all(|k| {
                    let u = k as f64 / n as f64;
                    let t = [here[0] + (q[0] - here[0]) * u, here[1] + (q[1] - here[1]) * u];
                    (k == 0 || k == n || inside_eo(guard, t[0], t[1])) && nearest_on_ring(lp, t).2 <= chip
                });
            if ok {
                pts = ring_from(&pts, seg, q);
                b.pn = c.zs.iter().position(|&x| x == zl[0]).map(|i| i + 1).unwrap_or(0) as u32;
                b.feed(Some(q[0]), Some(q[1]), None, c.feed, MoveKind::Link);
                linked = true;
            }
        }
    }
    let a = lead.as_ref().map(|l| l.s).unwrap_or(pts[0]);
    if !linked {
        b.rapid(None, None, Some(c.sz), MoveKind::Retract);
        b.rapid(Some(a[0]), Some(a[1]), None, MoveKind::Approach);
    }
    b.pn = 0;
    // a pocket ring is cut one depth at a time: it ramps down from the depth before, through the air of the pass above it
    // With a stepover of 45 % of the tool or less (a margin under half), the start of an inner ring is inside the slot the ring outside it just cut (and
    // levelled), so only the rings next to the walls ramp; the others plunge there, through air, and cut flat.
    let inner_plunge = job.pocket && c.ramp && c.so <= 45.0;
    let mut pz = if job.pocket && c.ramp { zl.first().and_then(|z| c.zs.iter().position(|q| q == z)).and_then(|i| i.checked_sub(1)).map(|i| c.zs[i]).unwrap_or(0.0) } else { 0.0 };
    if !linked {
        b.rapid(None, None, Some(c.z0 + 0.5), MoveKind::Approach);
        b.feed(None, None, Some(c.z0), c.plunge, MoveKind::Plunge);
        if pz < 0.0 { b.feed(None, None, Some(c.z0 + pz), c.plunge, MoveKind::Plunge); }
    }
    // whether the tool is at the end of an open line (so the next depth runs back along it)
    let mut at_end = false;
    for &z in zl {
        b.pn = c.zs.iter().position(|&q| q == z).map(|i| i + 1).unwrap_or(0) as u32;
        let tiv = if c.tabs_on && job.closed && z < c.ztab - 1e-9 { tab_iv(b, c, job, &pts) } else { None };
        if let Some(l) = &lead {
            // back to the start of the arc (it is in the waste, so this is free air), down, and onto the line
            b.feed(Some(l.s[0]), Some(l.s[1]), Some(c.z0 + pz), c.feed, MoveKind::LeadIn);
            b.feed(None, None, Some(c.z0 + z), c.plunge, MoveKind::Plunge);
            for q in &l.arc_in { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), c.feed, MoveKind::LeadIn); }
        }
        if let Some(iv) = tiv {
            tab_pass(b, c, &pts, z, &iv);
        } else if let (Some(h), Some((_, ang))) = (&helix, c.helix) {
            // down in a spiral at the start of the path (the tool is there, at the height of the pass above), a flat turn to clear the
            // floor of the hole, then the pass itself
            let per_turn = std::f64::consts::TAU * h.r * ang.to_radians().tan();
            let turns = ((pz - z) / per_turn).ceil().max(1.0);
            let sp = helix_steps(h.r);
            let n = (turns * sp as f64) as usize;
            for k in 1..=n {
                let th = h.th0 + h.sign * std::f64::consts::TAU * turns * k as f64 / n as f64;
                let q = if k == n { pts[0] } else { [h.c[0] + h.r * th.cos(), h.c[1] + h.r * th.sin()] };
                b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + pz + (z - pz) * k as f64 / n as f64), c.feed, MoveKind::Helix);
            }
            for k in 1..=sp {
                let th = h.th0 + h.sign * std::f64::consts::TAU * k as f64 / sp as f64;
                let q = if k == sp { pts[0] } else { [h.c[0] + h.r * th.cos(), h.c[1] + h.r * th.sin()] };
                b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), c.feed, MoveKind::Helix);
            }
            flat_run(b, c, &pts, job.closed, z, job.troch);
        } else if c.ramp && lead.is_none() && job.closed && (!job.pocket || c.kind == "pocket") && pts.len() > 2 && (!inner_plunge || job.gen == 0 || job.entry) {
            let mut lc = vec![0.0];
            let mut t = 0.0;
            for i in 1..pts.len() { t += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); lc.push(t); }
            for (i, q) in pts.iter().enumerate() { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + pz + (z - pz) * lc[i] / t), c.feed, MoveKind::Ramp); }
            // the sloped lap leaves a sloped floor, but the next lap ramps down from there and cuts deeper everywhere, so
            // only the last depth needs a flat lap to level the floor: 3 depth passes are 3 ramps and one flat lap, not 6 laps
            // a pocket ring is cut one depth at a time, so its last depth is the last of the operation; when the rings inside
            // plunge into the slot of the ones outside, those must leave a flat floor at every depth
            if if job.pocket { inner_plunge || c.zs.last() == Some(&z) } else { zl.last() == Some(&z) } {
                b.lap = true;
                flat_run(b, c, &pts, job.closed, z, job.troch);
                b.lap = false;
            }
        } else {
            // an open line is cut back and forth: each depth starts where the last one ended, instead of cutting a line
            // straight back across the work from the end to the start of the path at the new depth
            if !linked { b.feed(None, None, Some(c.z0 + z), c.plunge, MoveKind::Plunge); }
            if at_end { let r: Vec<[f64; 2]> = pts.iter().rev().copied().collect(); flat_run(b, c, &r, false, z, false); }
            else { flat_run(b, c, &pts, job.closed, z, job.troch); }
            if !job.closed { at_end = !at_end; }
        }
        if let Some(l) = &lead { for q in &l.arc_out { b.feed(Some(q[0]), Some(q[1]), Some(c.z0 + z), c.feed, MoveKind::LeadOut); } }
        pz = z;
    }
    // inside a pocket the tool stays down for the next ring to link to (run_jobs lifts it when the rings are done)
    if b.link_ok && job.pocket && zl.len() == 1 { b.last_ring = Some((zl[0], pts)); }
    else { b.last_ring = None; b.rapid(None, None, Some(c.sz), MoveKind::Retract); }
}

/// Why an operation that should cut something produced no toolpath, in words that tell the user what to change. `None` when it is not a case
/// we can name (the caller then says what it always said).
#[allow(clippy::too_many_arguments)]
pub(super) fn no_toolpath_reason(data: &ProjectData, k: usize, kind: &str, tool: &Tool, region: &[Path], closed: &[Path], ku: f64, un: &str) -> Option<String> {
    if !matches!(kind, "pocket" | "inside") { return None; }
    let pre = format!("Op {}: ", k + 1);
    let kname = if kind == "pocket" { "Pocket" } else { "Profile inside" };
    let fl = |v: f64| num(to_fixed(v / ku, if ku == 1.0 { 2 } else { 4 }));
    let tname = if tool.name.is_empty() { "tool".to_string() } else { tool_label(&tool.name) };
    if closed.is_empty() || region.is_empty() {
        return Some(format!("{pre}{kname} needs closed shapes, and this operation has none (open lines cannot be pocketed: close them, or use Profile on the line)."));
    }
    let width = narrowest_width(region, tool.dia);
    // the biggest cutter of the same kind (flat, ball...) in the project that does fit
    let fits = data.tools.iter().filter(|t| t.shape == tool.shape && t.dia > 0.0 && t.dia <= width - 0.05).max_by(|a, b| a.dia.total_cmp(&b.dia));
    let advice = match fits {
        Some(t) => format!("Use a tool of {} {un} or less (your {} fits), or make the shape bigger.", fl(width), tool_label(&t.name)),
        None => format!("Use a tool of {} {un} or less (none of your tools is that small), or make the shape bigger.", fl(width)),
    };
    Some(format!("{pre}{kname}: the {tname} is {} {un} wide, but the shape is only about {} {un} wide at its narrowest, so the tool does not fit inside. {advice}", fl(tool.dia), fl(width)))
}
