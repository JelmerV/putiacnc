//! Pocket operation: ring clearing, finishing pass and rest machining with a smaller flat cutter.
use crate::clip::Path;
use crate::i18n::tr_f;
use crate::model::*;
use super::super::cut::{finish_pass, mk_jobs, run_jobs, Job, OpCtx};
use super::super::emit::{op_pause, select_tool, tool_label, Em, ToolSt};
use super::super::geom::narrowest_width;
use super::super::{num, to_fixed};

/// Rest machining of a pocket: after the main cutter, a smaller flat cutter visits only what the main one could not reach.
#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn rest_pass(e: &mut Em, ts: &mut ToolSt, notes: &mut Vec<String>, data: &ProjectData, o: &Operation, k: usize, main: &OpCtx, region: &[Path], tool: &Tool, id: &str) {
    let pre = format!("Op {}: ", k + 1);
    let (ku, un) = (e.ku, if e.imp { "in" } else { "mm" });
    let Some(rt) = data.tools.iter().find(|t| t.id == id) else { notes.push(tr_f("{pre}rest machining skipped: its tool is not in the tool list.", &[("pre", &pre)])); return };
    if rt.shape != "flat" || tool.shape != "flat" { notes.push(tr_f("{pre}rest machining needs flat end mills (the main tool and the cleanup tool).", &[("pre", &pre)])); return; }
    if rt.dia >= tool.dia - 1e-9 { notes.push(tr_f("{pre}rest machining skipped: the cleanup tool ({v} {un}) must be smaller than the main tool ({v2} {un2}).", &[("pre", &pre), ("v", &num(to_fixed(rt.dia / ku, 4))), ("un", &un), ("v2", &num(to_fixed(tool.dia / ku, 4))), ("un2", &un)])); return; }
    if !(rt.dia > 0.0 && rt.so > 0.0 && rt.feed > 0.0 && rt.plunge > 0.0 && rt.pd > 0.0) { notes.push(tr_f("{pre}rest machining skipped: check the cleanup tool's values.", &[("pre", &pre)])); return; }
    let area = crate::rest::cleanup_region(region, tool.dia / 2.0, rt.dia / 2.0);
    if area.is_empty() { notes.push(tr_f("{pre}rest machining: nothing is left for the {v} {un} tool to clear.", &[("pre", &pre), ("v", &num(to_fixed(rt.dia / ku, 4))), ("un", &un)])); return; }
    let pd = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(tool.pd).min(rt.pd);
    let nz = (o.p.depth / pd - 1e-9).ceil().clamp(1.0, 5000.0) as usize;
    let zs: Vec<f64> = (0..nz).map(|i| -(o.p.depth / nz as f64) * (i as f64 + 1.0)).collect();
    let rctx = OpCtx { kind: "pocket", dia: rt.dia, so: rt.so, plunge: rt.plunge, feed: rt.feed, ramp: main.ramp, rev: main.rev, helix: None, adapt: false, z0: main.z0, sz: main.sz, zs: zs.clone(),
        tabs_on: false, ztab: 0.0, tab_w: 5.0, tab_n: 4.0, lead: 0.0, slow: 0.0, troch: None };
    let mut jobs = mk_jobs(&rctx, &area, &[], &[], rt.dia / 2.0);
    if jobs.is_empty() { notes.push(tr_f("{pre}rest machining: what is left is too narrow for the {v} {un} tool.", &[("pre", &pre), ("v", &num(to_fixed(rt.dia / ku, 4))), ("un", &un)])); return; }
    select_tool(e, ts, rt, main.sz, &num(to_fixed(rt.dia / ku, 4)), un);
    e.op_comment(format!("Operation {}: pocket, corners and narrow parts, tool {} {}", k + 1, num(to_fixed(rt.dia / ku, 4)), un));
    e.alt = true;
    run_jobs(e, &rctx, &mut jobs, &area, &zs, &[]);
    e.alt = false;
}

/// A pocket the main tool is too wide for is cut whole by its Corners tool, when it has one. Returns true when it cut something.
#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn try_rest_fallback(
    e: &mut Em, ts: &mut ToolSt, notes: &mut Vec<String>, data: &ProjectData, o: &Operation, k: usize, pre: &str,
    ctx: &OpCtx, region: &[Path], tool: &Tool, dia: f64, sz: f64, ku: f64, un: &str,
) -> bool {
    if let Some(id) = o.p.rest.as_deref() {
        let before = e.moves.len();
        rest_pass(e, ts, notes, data, o, k, ctx, region, tool, id);
        if e.moves.len() > before {
            let rn = data.tools.iter().find(|t| t.id == id).map(|t| tool_label(&t.name)).unwrap_or_default();
            notes.push(tr_f("{pre}the {tool} is wider than the shape (about {w} {un}), so the whole pocket is cut with the Corners tool, the {corners}.",
                &[("pre", &pre), ("tool", &tool_label(&tool.name)), ("w", &num(to_fixed(narrowest_width(region, dia) / ku, 2))), ("un", &un), ("corners", &rn)]));
            op_pause(e, ts, o, k, sz);
            return true;
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn emit_pocket(
    e: &mut Em, ts: &mut ToolSt, notes: &mut Vec<String>, data: &ProjectData, o: &Operation, k: usize,
    ctx: &OpCtx, jobs: &mut [Job], fin: &mut [Job], region: &[Path], zs: &[f64], fz: &[f64], tool: &Tool,
) {
    run_jobs(e, ctx, jobs, region, zs, &[]);
    finish_pass(e, ctx, fin, region, fz, o.p.f_pass.is_some(), k);
    if let Some(id) = o.p.rest.as_deref() {
        rest_pass(e, ts, notes, data, o, k, ctx, region, tool, id);
    }
}
