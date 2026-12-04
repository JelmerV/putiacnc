//! Variable-depth V-carving, flat-floor clearing and rest machining.
mod medial;

use crate::opkind::OpKind;
use medial::{Boundary, CutPath};
use crate::clip::{self, Path};
use crate::i18n::tr_f;
use crate::model::*;
use super::super::geom::{clean_paths, dist2, nearest_order, off_raw, path_f, S};
use super::super::oppath::{Cancel, GenError, MoveKind, PathBuilder};
use super::super::plan::{mk_jobs_cancel, run_jobs_checked, Job, OpCtx};
use super::super::{custom_tool, num, to_fixed, ShapeKind, ToolGeo};
use super::{jobs_bytes, op_header_comment, paths_bytes, prepare_cut, OpInput, Planned, Prepared, ResolvedTools, Strategy};

pub(in crate::toolpath) struct VCarve;

struct FlatClear {
    tool: Tool,
    ctx: OpCtx,
    layers: Vec<ClearLayer>,
}

struct ClearLayer {
    depth: f64,
    area: Vec<Path>,
    jobs: Vec<Job>,
    required_clearance: f64,
}

struct VCarveReady {
    tool: Tool,
    geo: ToolGeo,
    paths: Vec<CutPath>,
    boundary: Boundary,
    link_step: f64,
    flat_clear: Option<FlatClear>,
    z0: f64,
    sz: f64,
    pass_depth: f64,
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

/// The clipping engine returns each exterior followed by its holes.
fn components(region: &[Path]) -> impl Iterator<Item = &[Path]> {
    let mut starts = region.iter().enumerate()
        .filter_map(|(i, ring)| (clip::area(ring) > 0.0).then_some(i)).peekable();
    std::iter::from_fn(move || {
        let start = starts.next()?;
        Some(&region[start..starts.peek().copied().unwrap_or(region.len())])
    })
}

fn floor_area(region: &[Path], inset: f64, cancel: &Cancel) -> Result<Vec<Path>, GenError> {
    let mut floor = Vec::new();
    for component in components(region) {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        let exterior = &component[0];
        let too_narrow = (0..2).any(|axis| {
            let (lo, hi) = exterior.iter().map(|p| p[axis])
                .fold((i64::MAX, i64::MIN), |(lo, hi), val| (lo.min(val), hi.max(val)));
            (hi as f64 - lo as f64) <= 2.0 * inset * S
        });
        if !too_narrow && Boundary::new(component).may_fit_disk(inset, cancel)? {
            floor.extend(off_raw(component, -inset * S));
        }
    }
    Ok(floor)
}

/// A flat cutter must fit inside the cross-section at this depth, with
/// enough room for its radius and stock to leave at the sloped wall.
fn clear_layer(
    region: &[Path], boundary: &Boundary, ctx: &OpCtx, inset: f64,
    offset: f64, depth: f64, cancel: &Cancel,
) -> Result<ClearLayer, GenError> {
    let required_clearance = inset + offset;
    let padding = 0.04; // Thinning, arc chords and post rounding.
    let mut area = Vec::new();
    for component in components(region) {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        if Boundary::new(component).may_fit_disk(required_clearance + padding, cancel)? {
            area.extend(off_raw(component, -inset * S));
        }
    }
    let mut jobs = mk_jobs_cancel(ctx, &area, &[], &[], offset + padding, cancel)?;
    jobs.retain(|job| {
        let pts = path_f(&job.p, false, true);
        boundary.contains(pts[0]) && pts.windows(2)
            .all(|p| boundary.permits_flat(p[0], p[1], required_clearance))
    });
    Ok(ClearLayer { depth, area, jobs, required_clearance })
}

/// Conservative floor coverage of the planned end-mill rings. A closed
/// centerline sweeps its outward offset minus its inward offset. Using the
/// actual rings also accounts for regions missed by stepover and thinning.
fn remaining_floor(area: &[Path], jobs: &[Job], radius: f64, cancel: &Cancel) -> Result<Vec<Path>, GenError> {
    let mut swept = Vec::new();
    let radius = (radius - 0.015).max(0.0) * S;
    for job in jobs {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        let ring = std::slice::from_ref(&job.p);
        let outer = off_raw(ring, radius);
        let inner = off_raw(ring, -radius);
        swept.extend(clip::boolean(clip::BoolKind::Difference, &outer, &inner));
    }
    Ok(clip::boolean(clip::BoolKind::Difference, area, &swept))
}

/// Contours that fill a flat patch at the requested cusp spacing.
fn floor_rings_cancel(piece: &[Path], step: f64, z: f64, op_index: usize, cancel: &Cancel) -> Result<Vec<(Path, f64)>, GenError> {
    let mut out: Vec<(Path, f64)> = clean_paths(piece).into_iter().map(|p| (p, z)).collect();
    let (mut cur, mut st) = (piece.to_vec(), step);
    let mut rings = 0;
    loop {
        if cancel.is_cancelled() { return Err(GenError::Cancelled); }
        let next = off_raw(&cur, -st * S);
        let q = clean_paths(&next);
        if q.is_empty() { st /= 2.0; if st < 0.02 { return Ok(out); } continue; }
        // The skeleton does not clear a broad flat floor. Exhausting this
        // budget must refuse generation rather than export a partial floor.
        if rings == 4000 {
            return Err(tr_f("Operation {n}: the V-carve floor needs more than {limit} clearing rings. Choose a flat clearing tool or a wider-angle V-bit.", &[("n", &(op_index + 1)), ("limit", &4000)]).into());
        }
        cur = next;
        out.extend(q.into_iter().map(|p| (p, z)));
        rings += 1;
    }
}

fn offset_paths(region: &[Path], geo: &ToolGeo, sv: f64, zmax: f64, dmax: f64, cancel: &Cancel)
    -> Result<Vec<(Path, f64)>, GenError>
{
    let mut vr = Vec::new();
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
        if d < dmax - 1e-6 { for p in q { vr.push((p, z)); } }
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
    Ok(vr)
}

impl Strategy for VCarve {
    fn kinds(&self) -> &'static [OpKind] { &[OpKind::VCarve] }

    fn prepare(&self, input: &OpInput, cancel: &Cancel) -> Result<Prepared, GenError> {
        let (machine, o, k) = (input.machine, input.op, input.k);
        let pre = format!("Op {}: ", k + 1);
        let ku = input.units.factor();
        let un = input.units.name();
        let imp = input.units == Units::Imperial;
        let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
        let mut notes = Vec::new();
        let Some(setup) = prepare_cut(input, OpKind::VCarve, "", &mut notes)? else {
            return Ok(Prepared::new(notes, VCarvePrep::Empty, 0));
        };
        let geo = &setup.geo;
        let region = &setup.region;
        let ctx = &setup.ctx;
        let (dia, so, depth) = (setup.tool.dia, setup.tool.so, setup.depth);

        let mut flat_clear: Option<FlatClear> = None;
        if !(geo.cone || matches!(geo.shape, ShapeKind::Ball | ShapeKind::Arc)) {
            return Err(tr_f("Operation {n}: V-carve needs a V-bit, engraving, tapered, ball nose or arc profile tool (choose one in Manage…)", &[("n", &(k + 1))]).into());
        }
        let mut zmax = depth.min(geo.z_full);
        if depth > geo.z_full + 1e-6 {
            notes.push(tr_f("{pre}V-carve depth limited to {v} {un} (the tool diameter is reached).", &[("pre", &pre), ("v", &num(fl(zmax))), ("un", &un)]));
        }
        let sv = (dia * so / 100.0 * 0.25).min(0.3).max(0.05);
        // Rough from the top down, then finish the slopes and any floor the end mill could not reach.
        let boundary = Boundary::new(region);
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
                        let df = geo.r_at(zmax);
                        // r_at is linear for a sharp cone. Other cutter profiles
                        // can cut a shallower cross-section from a deeper tool
                        // position, so leave room for their full-depth envelope too.
                        let inset_at = |z: f64| geo.r_at(-z).max(df - geo.r_at(zmax + z));
                        let pd = o.p.vcarve_clear_pass(&rt);
                        let nz = (zmax / pd - 1e-9).ceil().max(1.0) as usize;
                        if nz > 5000 {
                            return Err(tr_f("Operation {n}: the flat end mill would need {passes} passes; raise its pass depth.", &[("n", &(k + 1)), ("passes", &nz)]).into());
                        }
                        let zs: Vec<f64> = (1..=nz).map(|i| -zmax * (i as f64 / nz as f64)).collect();
                        let mut rctx = OpCtx { kind: OpKind::Pocket, dia: rt.dia, so: rt.so, plunge: rt.plunge, feed: rt.feed, ramp: ctx.ramp, rev: o.p.dir != "conv", helix: None, adapt: false, z0: ctx.z0, sz: ctx.sz, zs: Vec::new(),
                            tabs_on: false, ztab: 0.0, tab_w: 5.0, tab_n: 4.0, lead: 0.0, slow: 0.0, troch: None, corners: None };
                        let radius = rt.dia / 2.0;
                        let wall_stock = o.p.vcarve_wall_stock();
                        let mut layers = Vec::new();
                        for &z in &zs {
                            let layer = clear_layer(region, &boundary, &rctx, inset_at(z), radius + wall_stock, z, cancel)?;
                            if layer.jobs.is_empty() {
                                // Deeper sections can only get smaller. If the
                                // first step does not fit, try a shallower cut.
                                if layers.is_empty() {
                                    let shallow = clear_layer(region, &boundary, &rctx, inset_at(z / 2.0), radius + wall_stock, z / 2.0, cancel)?;
                                    if !shallow.jobs.is_empty() { layers.push(shallow); }
                                }
                                break;
                            }
                            layers.push(layer);
                        }
                        if layers.is_empty() && wall_stock > 0.0 {
                            notes.push(tr_f("{pre}The end mill has no room with {v} {un} of wall stock. The V-bit cuts the floor.", &[("pre", &pre), ("v", &num(fl(wall_stock))), ("un", &un)]));
                        } else if layers.is_empty() {
                            notes.push(tr_f("{pre}There is no room for the {v} {un} end mill at the clearing depths. The V-bit carves it all.", &[("pre", &pre), ("v", &num(fl(rt.dia))), ("un", &un)]));
                        } else {
                            if layers.last().is_some_and(|layer| layer.depth > -zmax) {
                                notes.push(tr_f("{pre}The end mill roughs the wider areas first. The V-bit finishes to the flat depth.", &[("pre", &pre)]));
                            } else if wall_stock > 0.0 {
                                notes.push(tr_f("{pre}The end mill clears first, leaving {v} {un} at the floor walls for the V-bit.", &[("pre", &pre), ("v", &num(fl(wall_stock))), ("un", &un)]));
                            } else {
                                notes.push(tr_f("{pre}The flat end mill clears the reachable floor first.", &[("pre", &pre)]));
                            }
                            rctx.zs = layers.iter().map(|layer| layer.depth).collect();
                            flat_clear = Some(FlatClear { tool: rt, ctx: rctx, layers });
                        }
                    }
                }
            }
        }
        notes.push(tr_f("{pre}Effective V-carve depth limit: {v} {un}.", &[("pre", &pre), ("v", &num(fl(zmax))), ("un", &un)]));
        if o.p.tool2.is_some() && o.p.flat.is_none_or(|v| v <= 1e-6) {
            notes.push(tr_f("{pre}Set a flat depth to use the clearing tool.", &[("pre", &pre)]));
        }
        let sharp = geo.cone && geo.rt == 0.0;
        let floor_clear = flat_clear.as_ref().and_then(|fc| {
            fc.layers.last().filter(|layer| layer.depth == -zmax).map(|layer| (layer, fc.tool.dia / 2.0))
        });
        let floor = if sharp || floor_clear.is_some() {
            floor_area(region, geo.r_at(zmax), cancel)?
        } else {
            Vec::new()
        };
        let left = match floor_clear {
            Some((layer, radius)) => remaining_floor(&floor, &layer.jobs, radius, cancel)?,
            None => Vec::new(),
        };
        let perimeter = clean_paths(&floor);
        let keep_floor_connections = o.p.flat_mill().is_some();
        let medial_paths = if sharp {
            medial::paths(region, &perimeter, geo, zmax, keep_floor_connections, cancel)?
        } else { None };
        let paths = if let Some(mut paths) = medial_paths {
            // The skeleton generates the slopes up to the depth cap. Its
            // interior alone cannot level a two-dimensional flat floor.
            let step = sv.min(if floor_clear.is_some() { 0.13 } else { 0.24 } * geo.tn).max(0.02);
            let rings = if floor_clear.is_some() {
                let mut rings: Vec<_> = perimeter.into_iter().map(|p| (p, -zmax)).collect();
                // The perimeter pass already cuts within the floor tolerance in
                // a thin strip beside the wall. Avoid tracing this strip twice.
                let interior = off_raw(&floor, -0.075 * geo.tn * S);
                let rest = clip::boolean(clip::BoolKind::Intersect, &left, &interior);
                rings.extend(floor_rings_cancel(&rest, step, -zmax, k, cancel)?);
                rings
            } else {
                floor_rings_cancel(&floor, step, -zmax, k, cancel)?
            };
            for (p, _) in rings {
                if cancel.is_cancelled() { return Err(GenError::Cancelled); }
                let points = path_f(&p, ctx.rev, true);
                let Some(path) = boundary.floor_path(&points, geo, zmax) else {
                    return Err(tr_f("Operation {n}: could not validate the V-carve floor path.", &[("n", &(k + 1))]).into());
                };
                paths.push(path);
            }
            paths
        } else {
            if sharp && !region.is_empty() {
                notes.push(tr_f("{pre}The medial axis was unavailable; using offset paths.", &[("pre", &pre)]));
            } else if !sharp {
                notes.push(tr_f("{pre}This cutter profile uses offset paths.", &[("pre", &pre)]));
            }
            let dmax = if floor_clear.is_some() { geo.r_at(zmax) } else { f64::INFINITY };
            let mut rings = offset_paths(region, geo, sv, zmax, dmax, cancel)?;
            // The absolute floor remains valid if the iterative offsets stop early.
            if floor_clear.is_some() {
                rings.extend(perimeter.into_iter().map(|p| (p, -zmax)));
                rings.extend(floor_rings_cancel(&left, sv, -zmax, k, cancel)?);
            }
            rings.into_iter().filter_map(|(p, z)| {
                boundary.constant_path(&path_f(&p, ctx.rev, true), geo, -z)
            }).collect()
        };
        if !left.is_empty() {
            notes.push(tr_f("{pre}the V-bit clears the corners and narrow parts of the floor that the flat end mill is too big for.", &[("pre", &pre)]));
        }
        if paths.is_empty() && flat_clear.is_none() {
            notes.push(tr_f("{pre}no toolpath (tool too large?).", &[("pre", &pre)]));
            return Ok(Prepared::new(notes, VCarvePrep::Empty, 0));
        }

        let v_bytes = boundary.bytes() + paths.iter().map(|p| 32 + p.len() * std::mem::size_of::<[f64; 3]>()).sum::<usize>();
        let fc_bytes = flat_clear.as_ref().map_or(0, |fc| fc.layers.iter()
            .map(|layer| jobs_bytes(&layer.jobs) + paths_bytes(&layer.area)).sum());
        let v_depth = paths.iter().flatten().map(|p| -p[2]).fold(0.0_f64, f64::max);
        let clear_depth = flat_clear.as_ref().and_then(|fc| fc.layers.last()).map_or(0.0, |layer| -layer.depth);
        let reached = v_depth.max(clear_depth);
        if reached < zmax - 0.02 {
            notes.push(tr_f("{pre}The geometry reaches {v} {un}.", &[("pre", &pre), ("v", &num(fl(reached))), ("un", &un)]));
        }
        let pass_depth = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(setup.tool.pd).min(setup.tool.pd);
        if o.p.pass_depth.is_some_and(|p| p > pass_depth + 1e-6) && v_depth > pass_depth + 1e-6 {
            notes.push(tr_f("{pre}The V-bit uses multiple passes where needed to stay within its {v} {un} stepdown limit.", &[("pre", &pre), ("v", &num(fl(pass_depth))), ("un", &un)]));
        }
        Ok(Prepared::new(
            notes,
            VCarvePrep::Ready(Box::new(VCarveReady {
                tool: setup.tool,
                geo: setup.geo,
                paths,
                boundary,
                link_step: sv * 1.5,
                flat_clear,
                z0: setup.z0,
                sz: setup.sz,
                pass_depth,
            })),
            v_bytes + fc_bytes,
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
        let tools: ResolvedTools = [
            Some((ready.tool.clone(), None)),
            ready.flat_clear.as_ref().map(|fc| (fc.tool.clone(), Some(4))),
            None,
        ];
        if let Some(fc) = &ready.flat_clear {
            cut_floor(&mut b, ready, fc, input);
            b.rapid(None, None, Some(ready.sz), MoveKind::Retract);
        }

        b.tool(0, ready.sz);
        b.op_comment(op_header_comment(k, OpKind::VCarve, &ready.tool, &ready.geo, input.units));
        let order = if ready.paths.len() <= 2000 {
            let starts: Vec<_> = ready.paths.iter().map(|p| [p[0][0], p[0][1]]).collect();
            nearest_order(&starts, [b.cur[0], b.cur[1]])
        } else {
            (0..ready.paths.len()).collect()
        };
        for (idx, i) in order.into_iter().enumerate() {
            let points = &ready.paths[i];
            let [x, y, start_z] = points[0];
            let depth = points.iter().map(|p| -p[2]).fold(0.0_f64, f64::max);
            let passes = (depth / ready.pass_depth - 1e-9).ceil().max(1.0) as usize;
            b.pn = (idx + 1) as u32;
            let here = [b.cur[0], b.cur[1]];
            let entry = [x, y];
            if here != entry {
                // A connector never enters fresh material below the first-pass
                // cap. Lift in place first if the previous path ended deeper.
                let link_z = b.cur[2].max(ready.z0 + start_z.max(-depth / passes as f64));
                let radius = ready.geo.r_at(ready.z0 - link_z);
                if idx > 0 && link_z < ready.z0 && dist2(here, entry) <= ready.link_step.powi(2)
                    && ready.boundary.permits_flat(here, entry, radius)
                {
                    if b.cur[2] < link_z {
                        b.feed(None, None, Some(link_z), ready.tool.plunge, MoveKind::Link);
                    }
                    b.feed(Some(x), Some(y), None, ready.tool.feed, MoveKind::Link);
                } else {
                    b.rapid(None, None, Some(ready.sz), MoveKind::Retract);
                    b.rapid(Some(x), Some(y), None, MoveKind::Approach);
                }
            }
            if b.cur[2] > ready.z0 + 0.5 {
                b.rapid(None, None, Some(ready.z0 + 0.5), MoveKind::Approach);
            }
            for pass in 1..=passes {
                let limit = -depth * pass as f64 / passes as f64;
                let reversed = pass.is_multiple_of(2) && points.first() != points.last();
                let at = |i| points[if reversed { points.len() - 1 - i } else { i }];
                let entry_z = ready.z0 + at(0)[2].max(limit);
                if b.cur[2] != entry_z {
                    b.feed(None, None, Some(entry_z), ready.tool.plunge, MoveKind::Plunge);
                }
                for i in 1..points.len() {
                    let [x, y, z] = at(i);
                    let z = ready.z0 + z.max(limit);
                    let dz = b.cur[2] - z;
                    let len = (x - b.cur[0]).hypot(y - b.cur[1]).hypot(dz);
                    let feed = if dz > 0.0 { ready.tool.feed.min(ready.tool.plunge * len / dz) } else { ready.tool.feed };
                    b.feed(Some(x), Some(y), Some(z), feed, MoveKind::Cut);
                }
            }
        }
        b.rapid(None, None, Some(ready.sz), MoveKind::Retract);

        b.pause(o, k, ready.sz);
        let (path, marks, lead_skipped, helix_skipped) = b.finish();
        Ok(Planned { path, tools, notes: vec![], marks, lead_skipped, helix_skipped, produced: true })
    }
}

fn cut_floor(b: &mut PathBuilder, ready: &VCarveReady, fc: &FlatClear, input: &OpInput) {
    let diameter = num(to_fixed(fc.tool.dia / input.units.factor(), 4));
    let unit = input.units.name();
    b.tool(1, ready.sz);
    b.op_comment(format!("Operation {}: V-carve, flat floor, tool {diameter} {unit}", input.k + 1));
    for layer in &fc.layers {
        let mut jobs = layer.jobs.clone();
        let safe_link = |a, b| ready.boundary.permits_flat(a, b, layer.required_clearance);
        run_jobs_checked(b, &fc.ctx, &mut jobs, &layer.area, &[layer.depth], &[], Some(&safe_link));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::dressup::Role;

    #[test]
    fn actual_sweeps_leave_square_corners_and_narrow_floors() {
        let square = vec![[0, 0], [10000, 0], [10000, 10000], [0, 10000]];
        let narrow = vec![[20000, 0], [40000, 0], [40000, 2000], [20000, 2000]];
        let job = |p| Job { p, closed: true, role: Role::Line, iv: None, relief_r: 0.0 };
        let walls = job(vec![[1500, 1500], [8500, 1500], [8500, 8500], [1500, 8500]]);
        let middle = job(vec![[4000, 4000], [6000, 4000], [6000, 6000], [4000, 6000]]);
        let cancel = Cancel::never();
        let leftover = remaining_floor(&[square, narrow], &[walls, middle], 1.5, &cancel).unwrap();
        let inside = |x, y| crate::toolpath::geom::inside_eo(&leftover, x, y);
        assert!(inside(0.1, 0.1) && inside(30., 1.));
        assert!(!inside(5., 5.) && !inside(1.5, 5.));

        let rings = floor_rings_cancel(&leftover, 0.13, -2.5, 0, &cancel).unwrap();
        assert!(!rings.is_empty() && rings.iter().all(|(_, z)| *z == -2.5));
    }
}
