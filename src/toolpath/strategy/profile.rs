//! Profile (outside, inside, on line) and shared wall-finishing job construction and emission.
use crate::clip::Path;
use crate::i18n::tr_f;
use crate::model::*;
use super::super::cut::{finish_pass, mk_jobs, run_jobs, Job, OpCtx};
use super::super::emit::Em;
use super::super::geom::{off, S};
use super::super::{num, to_fixed, ShapeKind, ToolGeo};

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn prepare_jobs(
    o: &Operation, kind: &str, tool: &Tool, geo: &ToolGeo, ctx: &OpCtx,
    region: &[Path], closed: &[Path], open: &[Path],
    rr: f64, depth: f64, fz_limited: bool, ku: f64, un: &str, imp: bool, pre: &str, notes: &mut Vec<String>,
) -> (Vec<Job>, Vec<Job>) {
    let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
    let rm = if matches!(geo.shape, ShapeKind::Ball | ShapeKind::Arc) && depth < geo.z_full { geo.r_at(depth) } else { rr };
    if rm < rr - 1e-6 && kind != "online" { notes.push(tr_f("{pre}depth is below the ball radius, so the cut is narrower than the tool ({v} {un}).", &[("pre", &pre), ("v", &num(fl(rm * 2.0))), ("un", &un)])); }
    let mut jobs = mk_jobs(ctx, region, closed, open, rm);
    let mut fin: Vec<Job> = Vec::new();
    // stock to leave: the depth passes keep `wl` away from the walls, and a finishing pass cuts them to size
    if let Some(wl) = o.p.w_leave.filter(|v| *v > 0.0 && matches!(kind, "outside" | "inside" | "pocket")).map(|v| v.min(2.0)) {
        let rough = mk_jobs(ctx, region, closed, open, rm + wl);
        if rough.is_empty() {
            notes.push(tr_f("{pre}too narrow to leave {v} {un} on the walls: it is cut to size in one go.", &[("pre", &pre), ("v", &num(fl(wl))), ("un", &un)]));
        } else {
            fin = if kind == "pocket" { off(region, -rm * S).into_iter().map(|p| Job { p, closed: true, pocket: false, gen: 0, iv: None, troch: false, skin: false, entry: false }).collect() } else { std::mem::take(&mut jobs) };
            jobs = rough;
            notes.push(tr_f("{pre}the walls are cut {v} {un} oversize in the depth passes, then to size in a finishing pass.", &[("pre", &pre), ("v", &num(fl(wl))), ("un", &un)]));
            if fz_limited { notes.push(tr_f("{pre}the finishing pass goes down in steps of at most {v} {un}: the tool's cut length.", &[("pre", &pre), ("v", &num(fl(tool.flute))), ("un", &un)])); }
        }
    }
    (jobs, fin)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn emit_by_pass(e: &mut Em, ctx: &OpCtx, geo: &ToolGeo, region: &[Path], closed: &[Path], open: &[Path], zs: &[f64]) {
    for &z in zs {
        let mut jb = mk_jobs(ctx, region, closed, open, geo.r_at(-z));
        let guard: Vec<Path> = jb.iter().filter(|j| !j.pocket || j.gen == 0).map(|j| j.p.clone()).collect();
        run_jobs(e, ctx, &mut jb, region, &[z], &guard);
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn emit_profile(e: &mut Em, ctx: &OpCtx, jobs: &mut [Job], fin: &mut [Job], region: &[Path], zs: &[f64], fz: &[f64], own_fin: bool, k: usize) {
    let guard: Vec<Path> = jobs.iter().filter(|j| !j.pocket || j.gen == 0).map(|j| j.p.clone()).collect();
    run_jobs(e, ctx, jobs, region, zs, &guard);
    finish_pass(e, ctx, fin, region, fz, own_fin, k);
}
