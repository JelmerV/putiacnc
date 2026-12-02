//! V-carve operation: offset rings with thin-part refinement, plus optional flat-floor clearing and corner cleanup.
use crate::clip::{self, Path};
use crate::i18n::tr_f;
use crate::model::*;
use super::super::geom::{clean_paths, off_raw, path_f, S};
use super::super::oppath::{Cancel, GenError, MoveKind, PathBuilder};
use super::super::plan::{mk_jobs_cancel, run_jobs, Job, OpCtx};
use super::super::{custom_tool, num, to_fixed, ShapeKind, ToolGeo};
use super::{jobs_bytes, op_header_comment, paths_bytes, prepare_cut, OpInput, Planned, Prepared, ResolvedTools, Strategy};

pub(in crate::toolpath) struct VCarve;

struct FlatClear {
    tool: Tool,
    area: Vec<Path>,
    ctx: OpCtx,
    jobs: Vec<Job>,
    zs: Vec<f64>,
}

struct VCarveReady {
    tool: Tool,
    geo: ToolGeo,
    vr: Vec<(Path, f64)>,
    flat_clear: Option<FlatClear>,
    rev: bool,
    z0: f64,
    sz: f64,
    hop: f64,
}

enum VCarvePrep {
    Empty,
    Ready(Box<VCarveReady>),
}

/// The parts of `cur` (a V-carve ring region at offset `d`) that are gone from `next` (the region `step` further in): thin parts of the shape that
/// died out between the two rings. Their middle is carved with finer steps, as rings at the depth that goes with their distance from the edge
/// (never deeper than the true distance, so it cannot cut too far). Parts too small for a 0.04 mm step are left to the V-bit's own width.
#[allow(clippy::too_many_arguments)]
fn lost_parts(cur: &[Path], next: &[Path], step: f64, d: f64, geo: &ToolGeo, zmax: f64, dmax: f64, cancel: &Cancel) -> Vec<(Path, f64)> {
    let grown = if next.is_empty() { Vec::new() } else { off_raw(next, step * S) };
    let mut c = clip::boolean(clip::BoolKind::Difference, &clip::simplify_even_odd(cur), &grown);
    let mut out = Vec::new();
    let (mut s, mut st) = (0.0, step / 2.0);
    for _ in 0..40 {
        if cancel.is_cancelled() { return Vec::new(); }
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
#[cfg_attr(not(test), allow(dead_code))]
pub(in crate::toolpath) fn floor_rings(piece: &[Path], step: f64, z: f64) -> Vec<(Path, f64)> {
    floor_rings_cancel(piece, step, z, &Cancel::never()).unwrap_or_default()
}

fn floor_rings_cancel(piece: &[Path], step: f64, z: f64, cancel: &Cancel) -> Result<Vec<(Path, f64)>, GenError> {
    let mut out: Vec<(Path, f64)> = clean_paths(piece).into_iter().map(|p| (p, z)).collect();
    let (mut cur, mut st) = (piece.to_vec(), step);
    for _ in 0..4000 {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        let next = off_raw(&cur, -st * S);
        let q = clean_paths(&next);
        if q.is_empty() { st /= 2.0; if st < 0.02 { break; } continue; }
        cur = next;
        out.extend(q.into_iter().map(|p| (p, z)));
    }
    Ok(out)
}

impl Strategy for VCarve {
    fn kinds(&self) -> &'static [&'static str] { &["vcarve"] }

    fn prepare(&self, input: &OpInput, cancel: &Cancel) -> Result<Prepared, GenError> {
        let (data, machine, o, k) = (input.data, input.machine, input.op, input.k);
        let pre = format!("Op {}: ", k + 1);
        let ku = input.units.factor();
        let un = input.units.name();
        let imp = input.units == Units::Imperial;
        let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
        let mut notes = Vec::new();
        let Some(setup) = prepare_cut(input, "vcarve", "", &mut notes)? else {
            return Ok(Prepared::new(notes, VCarvePrep::Empty, 0));
        };
        let geo = &setup.geo;
        let region = &setup.region;
        let ctx = &setup.ctx;
        let (dia, so, depth) = (setup.tool.dia, setup.tool.so, setup.depth);

        let mut vr: Vec<(Path, f64)> = Vec::new();
        let mut flat_clear: Option<FlatClear> = None;
        if !(geo.cone || matches!(geo.shape, ShapeKind::Ball | ShapeKind::Arc)) {
            return Err(tr_f("Operation {n}: V-carve needs a V-bit, engraving, tapered, ball nose or arc profile tool (choose one in Manage…)", &[("n", &(k + 1))]).into());
        }
        let mut zmax = depth.min(geo.z_full);
        if depth > geo.z_full + 1e-6 {
            notes.push(tr_f("{pre}V-carve depth limited to {v} {un} (the tool diameter is reached).", &[("pre", &pre), ("v", &num(fl(zmax))), ("un", &un)]));
        }
        let sv = (dia * so / 100.0 * 0.25).min(0.3).max(0.05);
        // a flat floor: the V-bit carves only the sloped band down to the flat depth, and a flat end mill clears the floor inside it
        let mut dmax = f64::INFINITY;
        let mut left: Vec<Path> = Vec::new();
        if let Some(fd) = o.p.flat.filter(|v| *v > 1e-6) {
            if fd < zmax - 1e-9 { zmax = fd; }
            else if fd > zmax + 1e-9 {
                notes.push(tr_f("{pre}the flat depth ({v} {un}) is deeper than the V-carve depth, so it is {v2} {un2}.", &[("pre", &pre), ("v", &num(fl(fd))), ("un", &un), ("v2", &num(fl(zmax))), ("un2", &un)]));
            }
            if o.p.tool2.is_some() {
                match input.tools.second {
                    None => notes.push(tr_f("{pre}the flat end mill is not in the tool list: the V-bit clears the floor.", &[("pre", &pre)])),
                    Some(rt) if rt.shape != "flat" || !(rt.dia > 0.0 && rt.so > 0.0 && rt.feed > 0.0 && rt.plunge > 0.0 && rt.pd > 0.0) =>
                        notes.push(tr_f("{pre}\"Clear with\" needs a flat end mill with its values set: the V-bit clears the floor.", &[("pre", &pre)])),
                    Some(rt) => {
                        // this operation's own values for the flat end mill (the V-bit's are `custom`)
                        let rt = match &o.p.custom2 {
                            Some(cf) => custom_tool(cf, rt, machine, &mut notes, &pre, "flat end mill"),
                            None => rt.clone(),
                        };
                        // how far in from the edge the V-bit's wall reaches the flat depth: from there inwards the floor is flat
                        let (mut lo, mut hi) = (0.0_f64, geo.r);
                        for _ in 0..50 { let mid = (lo + hi) / 2.0; if geo.rise(mid) < zmax { lo = mid } else { hi = mid } }
                        let df = hi;
                        let area = off_raw(region, -df * S);
                        let pd = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(rt.pd).min(rt.pd);
                        let nz = (zmax / pd - 1e-9).ceil().clamp(1.0, 5000.0) as usize;
                        let zs: Vec<f64> = (0..nz).map(|i| -(zmax / nz as f64) * (i as f64 + 1.0)).collect();
                        let rctx = OpCtx { kind: "pocket", dia: rt.dia, so: rt.so, plunge: rt.plunge, feed: rt.feed, ramp: ctx.ramp, rev: o.p.dir != "conv", helix: None, adapt: false, z0: ctx.z0, sz: ctx.sz, zs: zs.clone(),
                            tabs_on: false, ztab: 0.0, tab_w: 5.0, tab_n: 4.0, lead: 0.0, slow: 0.0, troch: None, corners: None };
                        let fj = if area.is_empty() { Vec::new() } else { mk_jobs_cancel(&rctx, &area, &[], &[], rt.dia / 2.0, cancel)? };
                        if fj.is_empty() {
                            notes.push(tr_f("{pre}the flat floor is too narrow for the {v} {un} end mill (or there is none): the V-bit carves it all.", &[("pre", &pre), ("v", &num(fl(rt.dia))), ("un", &un)]));
                        } else {
                            dmax = df;
                            left = floor_left(&area, rt.dia / 2.0);
                            flat_clear = Some(FlatClear { tool: rt, area, ctx: rctx, jobs: fj, zs });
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
        type RingCheck = (usize, Vec<Path>, Vec<Path>, f64, f64);
        let mut checks: Vec<RingCheck> = Vec::new();
        for _ in 1..3000 {
            if cancel.is_cancelled() { return Err(GenError::Cancelled); }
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
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        {
            use rayon::prelude::*;
            let found: Vec<Vec<(Path, f64)>> = checks.par_iter().map(|(_, c, n, st, dd)| {
                if cancel.is_cancelled() { Vec::new() } else { lost_parts(c, n, *st, *dd, geo, zmax, dmax, cancel) }
            }).collect();
            if cancel.is_cancelled() { return Err(GenError::Cancelled); }
            // from the back, so the insert positions of the earlier rings stay right
            for ((at, ..), parts) in checks.iter().zip(found).rev() { vr.splice(*at..*at, parts); }
        }
        // the last full step overshoots the centre line: finish with smaller steps so that narrow parts
        // are carved right to their middle, not left with a ridge
        let mut step = sv;
        for _ in 0..40 {
            if cancel.is_cancelled() { return Err(GenError::Cancelled); }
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
            vr.extend(floor_rings_cancel(&left, sv, -zmax, cancel)?);
            notes.push(tr_f("{pre}the V-bit clears the corners and narrow parts of the floor that the flat end mill is too big for.", &[("pre", &pre)]));
        }
        if flat_clear.is_some() && d < dmax - 1e-3 {
            // the shape ran out before the flat depth was reached: the V-bit has done it all
            flat_clear = None;
            notes.push(tr_f("{pre}the shape is narrower than the flat floor needs, so the V-bit carves it all and the flat end mill is not used.", &[("pre", &pre)]));
        }
        if vr.is_empty() {
            notes.push(tr_f("{pre}no toolpath (tool too large?).", &[("pre", &pre)]));
            return Ok(Prepared::new(notes, VCarvePrep::Empty, 0));
        }

        let vr_bytes: usize = vr.iter().map(|(p, _)| 32 + p.len() * std::mem::size_of::<[i64; 2]>()).sum();
        let fc_bytes = flat_clear.as_ref().map_or(0, |fc| jobs_bytes(&fc.jobs) + paths_bytes(&fc.area));
        Ok(Prepared::new(
            notes,
            VCarvePrep::Ready(Box::new(VCarveReady {
                tool: setup.tool,
                geo: setup.geo,
                vr,
                flat_clear,
                rev: setup.ctx.rev,
                z0: setup.z0,
                sz: setup.sz,
                hop: data.job.safe.min(1.0),
            })),
            vr_bytes + fc_bytes,
        ))
    }

    fn plan(&self, prep: &Prepared, input: &OpInput, from: [f64; 3]) -> Result<Planned, GenError> {
        let Some(vp) = prep.inner.downcast_ref::<VCarvePrep>() else {
            return Err(GenError::Failed("internal: wrong prepared state for VCarve".into()));
        };
        let VCarvePrep::Ready(ready) = vp else {
            return Ok(Planned::empty(from));
        };
        let (o, k) = (input.op, input.k);
        let mut b = PathBuilder::new(k, from);
        let mut tools: ResolvedTools = [Some((ready.tool.clone(), None)), None, None];

        b.tool(0, ready.sz);
        b.op_comment(op_header_comment(k, "vcarve", &ready.tool, &ready.geo, input.units));
        for (idx, (p, z)) in ready.vr.iter().enumerate() {
            let mut pts = path_f(p, ready.rev, true);
            let a = pts[0];
            b.pn = (idx + 1) as u32;
            b.rapid(None, None, Some(if idx > 0 { ready.z0 + ready.hop } else { ready.sz }), MoveKind::Retract);
            b.rapid(Some(a[0]), Some(a[1]), None, MoveKind::Approach);
            b.feed(None, None, Some(ready.z0 + z), ready.tool.plunge, MoveKind::Plunge);
            for q in pts.drain(..) { b.feed(Some(q[0]), Some(q[1]), Some(ready.z0 + z), ready.tool.feed, MoveKind::Cut); }
        }
        b.rapid(None, None, Some(ready.sz), MoveKind::Retract);

        // then the flat floor with the flat end mill, down to the flat depth
        if let Some(fc) = &ready.flat_clear {
            let ku = input.units.factor();
            let un2 = input.units.name();
            let dia_txt = num(to_fixed(fc.tool.dia / ku, 4));
            tools[1] = Some((fc.tool.clone(), Some(4)));
            b.tool(1, ready.sz);
            b.op_comment(format!("Operation {}: V-carve, flat floor, tool {} {}", k + 1, dia_txt, un2));
            let mut fj = fc.jobs.clone();
            run_jobs(&mut b, &fc.ctx, &mut fj, &fc.area, &fc.zs, &[]);
        }
        b.pause(o, k, ready.sz);
        let (path, marks, lead_skipped, helix_skipped) = b.finish();
        Ok(Planned { path, tools, notes: vec![], marks, lead_skipped, helix_skipped, produced: true })
    }
}
