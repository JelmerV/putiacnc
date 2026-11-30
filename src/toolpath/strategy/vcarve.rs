//! V-carve operation: offset rings with thin-part refinement, plus optional flat-floor clearing and corner cleanup.
use crate::clip::{self, Path};
use crate::i18n::tr_f;
use crate::model::*;
use super::super::cut::{mk_jobs, run_jobs, Job, OpCtx};
use super::super::emit::{select_tool, Em, ToolSt};
use super::super::geom::{clean_paths, off_raw, path_f, S};
use super::super::{custom_tool, num, to_fixed, ShapeKind, ToolGeo};

/// The parts of `cur` (a V-carve ring region at offset `d`) that are gone from `next` (the region `step` further in): thin parts of the shape that
/// died out between the two rings. Their middle is carved with finer steps, as rings at the depth that goes with their distance from the edge
/// (never deeper than the true distance, so it cannot cut too far). Parts too small for a 0.04 mm step are left to the V-bit's own width.
fn lost_parts(cur: &[Path], next: &[Path], step: f64, d: f64, geo: &ToolGeo, zmax: f64, dmax: f64) -> Vec<(Path, f64)> {
    let grown = if next.is_empty() { Vec::new() } else { off_raw(next, step * S) };
    let mut c = clip::boolean(clip::BoolKind::Difference, &clip::simplify_even_odd(cur), &grown);
    let mut out = Vec::new();
    let (mut s, mut st) = (0.0, step / 2.0);
    for _ in 0..40 {
        if st < 0.04 || d + s + st > dmax { break; }
        let n = off_raw(&c, -st * S);
        let q = clean_paths(&n);
        if q.is_empty() { st /= 2.0; continue; }
        c = n;
        s += st;
        let z = -geo.rise(d + s).min(zmax);
        for p in q { out.push((p, z)); }
    }
    out
}

/// The part of a flat floor that the flat end mill cannot reach: the corners it is too round for and the parts narrower than it is.
/// (The floor minus the floor opened by the cutter's radius.) Slivers a few hundredths of a millimetre wide are rounding noise, not floor.
pub(in crate::toolpath) fn floor_left(area: &[Path], r: f64) -> Vec<Path> {
    let reach = off_raw(&off_raw(area, -r * S), r * S);
    clip::boolean(clip::BoolKind::Difference, &clip::simplify_even_odd(area), &reach).into_iter().filter(|p| clip::area(p).abs() > 0.02 * S * S).collect()
}

/// V-bit rings that clear a flat piece of floor with the tip at the floor's depth `z`: the outline, then outlines stepping inwards, with
/// finer steps for the last bit so a narrow piece is carved right along its middle. The cone only cuts above its tip, so it never
/// goes below the floor.
pub(in crate::toolpath) fn floor_rings(piece: &[Path], step: f64, z: f64) -> Vec<(Path, f64)> {
    let mut out: Vec<(Path, f64)> = clean_paths(piece).into_iter().map(|p| (p, z)).collect();
    let (mut cur, mut st) = (piece.to_vec(), step);
    for _ in 0..4000 {
        let next = off_raw(&cur, -st * S);
        let q = clean_paths(&next);
        if q.is_empty() { st /= 2.0; if st < 0.02 { break; } continue; }
        cur = next;
        out.extend(q.into_iter().map(|p| (p, z)));
    }
    out
}

pub(in crate::toolpath) type FlatClear<'a> = (Tool, Vec<Path>, OpCtx<'a>, Vec<Job>, Vec<f64>);

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn prepare_vcarve<'a>(
    data: &ProjectData, machine: &Machine, o: &Operation, k: usize, pre: &str,
    geo: &ToolGeo, region: &[Path], ctx: &OpCtx, dia: f64, so: f64, depth: f64,
    ku: f64, un: &str, imp: bool, notes: &mut Vec<String>,
) -> Result<(Vec<(Path, f64)>, Option<FlatClear<'a>>), String> {
    let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
    let mut vr: Vec<(Path, f64)> = Vec::new();
    let mut flat_clear: Option<FlatClear<'a>> = None;
    if !(geo.cone || matches!(geo.shape, ShapeKind::Ball | ShapeKind::Arc)) { return Err(tr_f("Operation {n}: V-carve needs a V-bit, engraving, tapered, ball nose or arc profile tool (choose one in Manage…)", &[("n", &(k + 1))])); }
    let mut zmax = depth.min(geo.z_full);
    if depth > geo.z_full + 1e-6 { notes.push(tr_f("{pre}V-carve depth limited to {v} {un} (the tool diameter is reached).", &[("pre", &pre), ("v", &num(fl(zmax))), ("un", &un)])); }
    let sv = (dia * so / 100.0 * 0.25).min(0.3).max(0.05);
    // a flat floor: the V-bit carves only the sloped band down to the flat depth, and a flat end mill clears the floor inside it
    let mut dmax = f64::INFINITY;
    let mut left: Vec<Path> = Vec::new();
    if let Some(fd) = o.p.flat.filter(|v| *v > 1e-6) {
        if fd < zmax - 1e-9 { zmax = fd; }
        else if fd > zmax + 1e-9 { notes.push(tr_f("{pre}the flat depth ({v} {un}) is deeper than the V-carve depth, so it is {v2} {un2}.", &[("pre", &pre), ("v", &num(fl(fd))), ("un", &un), ("v2", &num(fl(zmax))), ("un2", &un)])); }
        if let Some(id) = o.p.tool2.as_deref() {
            match data.tools.iter().find(|t| t.id == id) {
                None => notes.push(tr_f("{pre}the flat end mill is not in the tool list: the V-bit clears the floor.", &[("pre", &pre)])),
                Some(rt) if rt.shape != "flat" || !(rt.dia > 0.0 && rt.so > 0.0 && rt.feed > 0.0 && rt.plunge > 0.0 && rt.pd > 0.0) =>
                    notes.push(tr_f("{pre}\"Clear with\" needs a flat end mill with its values set: the V-bit clears the floor.", &[("pre", &pre)])),
                Some(rt) => {
                    // this operation's own values for the flat end mill (the V-bit's are `custom`)
                    let rt_own;
                    let rt = match &o.p.custom2 { Some(cf) => { rt_own = custom_tool(cf, rt, machine, notes, pre, "flat end mill"); &rt_own } None => rt };
                    // how far in from the edge the V-bit's wall reaches the flat depth: from there inwards the floor is flat
                    let (mut lo, mut hi) = (0.0_f64, geo.r);
                    for _ in 0..50 { let mid = (lo + hi) / 2.0; if geo.rise(mid) < zmax { lo = mid } else { hi = mid } }
                    let df = hi;
                    let area = off_raw(region, -df * S);
                    let pd = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(rt.pd).min(rt.pd);
                    let nz = (zmax / pd - 1e-9).ceil().clamp(1.0, 5000.0) as usize;
                    let zs: Vec<f64> = (0..nz).map(|i| -(zmax / nz as f64) * (i as f64 + 1.0)).collect();
                    let rctx = OpCtx { kind: "pocket", dia: rt.dia, so: rt.so, plunge: rt.plunge, feed: rt.feed, ramp: ctx.ramp, rev: o.p.dir != "conv", helix: None, adapt: false, z0: ctx.z0, sz: ctx.sz, zs: zs.clone(),
                        tabs_on: false, ztab: 0.0, tab_w: 5.0, tab_n: 4.0, lead: 0.0, slow: 0.0, troch: None };
                    let fj = if area.is_empty() { Vec::new() } else { mk_jobs(&rctx, &area, &[], &[], rt.dia / 2.0) };
                    if fj.is_empty() {
                        notes.push(tr_f("{pre}the flat floor is too narrow for the {v} {un} end mill (or there is none): the V-bit carves it all.", &[("pre", &pre), ("v", &num(fl(rt.dia))), ("un", &un)]));
                    } else {
                        dmax = df;
                        left = floor_left(&area, rt.dia / 2.0);
                        flat_clear = Some((rt.clone(), area, rctx, fj, zs));
                    }
                }
            }
        }
    }
    let mut cur = region.to_vec();
    let mut d = 0.0;
    // parts of the shape that die out between a ring and the next (a thin stroke, a narrow arm) would be left with a ridge up to the
    // step wide along their middle: carve their middle with finer steps. Each ring's check only needs that ring and the next, so the
    // checks are collected here and run side by side afterwards; their results go in front of the ring they belong to, as before.
    let mut checks: Vec<(usize, Vec<Path>, Vec<Path>, f64, f64)> = Vec::new();
    for _ in 1..3000 {
        let step = sv.min(dmax - d);
        if step < 1e-6 { break; }
        let next = off_raw(&cur, -step * S);
        let q = clean_paths(&next);
        if q.is_empty() { break; }
        checks.push((vr.len(), cur.clone(), next.clone(), step, d));
        cur = next;
        d += step;
        let z = -geo.rise(d).min(zmax);
        for p in q { vr.push((p, z)); }
    }
    {
        use rayon::prelude::*;
        let found: Vec<Vec<(Path, f64)>> = checks.par_iter().map(|(_, c, n, st, dd)| lost_parts(c, n, *st, *dd, geo, zmax, dmax)).collect();
        // from the back, so the insert positions of the earlier rings stay right
        for ((at, ..), parts) in checks.iter().zip(found).rev() { vr.splice(*at..*at, parts); }
    }
    // the last full step overshoots the centre line: finish with smaller steps so that narrow parts
    // are carved right to their middle, not left with a ridge
    let mut step = sv;
    for _ in 0..40 {
        if d >= dmax - 1e-6 { break; }
        step /= 2.0;
        if step < 0.01 { break; }
        let next = off_raw(&cur, -step * S);
        let q = clean_paths(&next);
        if q.is_empty() { continue; }
        cur = next;
        d += step;
        let z = -geo.rise(d).min(zmax);
        for p in q { vr.push((p, z)); }
        step *= 2.0; // it fitted: try the same step again
    }
    // the corners and narrow parts of the floor that the end mill cannot get into: the V-bit clears them, tip at the floor's depth
    if flat_clear.is_some() && d >= dmax - 1e-3 && !left.is_empty() {
        vr.extend(floor_rings(&left, sv, -zmax));
        notes.push(tr_f("{pre}the V-bit clears the corners and narrow parts of the floor that the flat end mill is too big for.", &[("pre", &pre)]));
    }
    if flat_clear.is_some() && d < dmax - 1e-3 {
        // the shape ran out before the flat depth was reached: the V-bit has done it all
        flat_clear = None;
        notes.push(tr_f("{pre}the shape is narrower than the flat floor needs, so the V-bit carves it all and the flat end mill is not used.", &[("pre", &pre)]));
    }
    Ok((vr, flat_clear))
}

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn emit_vcarve(
    e: &mut Em, ts: &mut ToolSt, data: &ProjectData, k: usize,
    vr: &[(Path, f64)], flat_clear: &mut Option<FlatClear<'_>>,
    rev: bool, z0: f64, sz: f64, plunge: f64, feed: f64,
) {
    let hop = data.job.safe.min(1.0);
    for (idx, (p, z)) in vr.iter().enumerate() {
        let mut pts = path_f(p, rev, true);
        let a = pts[0];
        e.pn = idx + 1;
        e.rapid(None, None, Some(if idx > 0 { z0 + hop } else { sz }));
        e.rapid(Some(a[0]), Some(a[1]), None);
        e.feed(None, None, Some(z0 + z), plunge);
        for q in pts.drain(..) { e.feed(Some(q[0]), Some(q[1]), Some(z0 + z), feed); }
    }
    e.rapid(None, None, Some(sz));
    // then the flat floor with the flat end mill, down to the flat depth
    if let Some((rt, area, rctx, mut fj, zs)) = flat_clear.take() {
        let (ku, un2) = (e.ku, if e.imp { "in" } else { "mm" });
        let dia_txt = num(to_fixed(rt.dia / ku, 4));
        select_tool(e, ts, &rt, sz, &dia_txt, un2);
        e.op_comment(format!("Operation {}: V-carve, flat floor, tool {} {}", k + 1, dia_txt, un2));
        e.alt = true;
        run_jobs(e, &rctx, &mut fj, &area, &zs, &[]);
        e.alt = false;
    }
}
