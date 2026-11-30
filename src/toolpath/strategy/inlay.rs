//! Inlay pocket and inlay plug operations: V-bit sloped walls paired with a flat end mill clearing / cutout pass.
use crate::clip::Path;
use crate::i18n::tr_f;
use crate::model::*;
use super::super::cut::{cut, mk_jobs, OpCtx};
use super::super::emit::{select_tool, Em, ToolSt};
use super::super::geom::{clean_paths, off, off_raw, path_f, S};
use super::super::{custom_tool, num, to_fixed, ToolGeo};

/// Trace closed rings with a V-bit, each at its own depth (the tip's Z).
fn emit_rings(e: &mut Em, rings: &[(Path, f64)], rev: bool, z0: f64, sz: f64, hop: f64, plunge: f64, feed: f64) {
    for (idx, (p, z)) in rings.iter().enumerate() {
        let pts = path_f(p, rev, true);
        let a = pts[0];
        e.pn = idx + 1;
        e.rapid(None, None, Some(if idx > 0 { z0 + hop } else { sz }));
        e.rapid(Some(a[0]), Some(a[1]), None);
        e.feed(None, None, Some(z0 + z), plunge);
        for q in pts { e.feed(Some(q[0]), Some(q[1]), Some(z0 + z), feed); }
    }
    e.rapid(None, None, Some(sz));
}

/// Runs an `inlay` (female pocket) or `plug` (male boss) operation. Returns `Ok(true)` when toolpaths were emitted,
/// `Ok(false)` when there were no closed shapes to cut.
#[allow(clippy::too_many_arguments)]
pub(in crate::toolpath) fn inlay_op(
    e: &mut Em, ts: &mut ToolSt, notes: &mut Vec<String>, data: &ProjectData, machine: &Machine,
    o: &Operation, k: usize, pre: &str, tool: &Tool, geo: &ToolGeo, region: &[Path],
    depth: f64, z0: f64, sz: f64, ku: f64, un: &str, imp: bool,
) -> Result<bool, String> {
    let fl = |v: f64| to_fixed(v / ku, if imp { 4 } else { 3 });
    let (dia, so, feed, plunge) = (tool.dia, tool.so, tool.feed, tool.plunge);
    let st = &data.stock;
    let female = o.p.kind == "inlay";
    let label = if female { "inlay pocket" } else { "inlay plug" };
    if !geo.cone { return Err(tr_f("Operation {n}: an inlay needs a V-bit, engraving or tapered tool; choose one in Manage…", &[("n", &(k + 1))])); }
    let Some(ft) = o.p.tool2.as_deref().and_then(|id| data.tools.iter().find(|t| t.id == id)) else {
        return Err(tr_f("Operation {n}: choose the flat end mill that clears the pocket and cuts the plug out", &[("n", &(k + 1))]));
    };
    if ToolGeo::new(ft).cone { return Err(tr_f("Operation {n}: the clearing tool of an inlay must be a flat end mill", &[("n", &(k + 1))])); }
    let ft_own;
    let ft = match &o.p.custom2 { Some(cf) => { ft_own = custom_tool(cf, ft, machine, notes, pre, "flat end mill"); &ft_own } None => ft };
    if !(ft.dia > 0.0 && ft.pd > 0.0 && ft.so > 0.0 && ft.feed > 0.0 && ft.plunge > 0.0) {
        return Err(tr_f("Operation {n}: check the clearing tool's values", &[("n", &(k + 1))]));
    }
    if region.is_empty() { notes.push(tr_f("{pre}no closed shapes to cut.", &[("pre", &pre)])); return Ok(false); }
    if geo.rt > 1e-9 { notes.push(tr_f("{pre}the inlay assumes a sharp V-bit tip; with a tip radius the plug will not fit exactly.", &[("pre", &pre)])); }
    let tn = geo.tn;
    let pdepth = depth.min(geo.z_full);
    if depth > geo.z_full + 1e-6 { notes.push(tr_f("{pre}depth limited to {v} {un} (the V-bit diameter is reached).", &[("pre", &pre), ("v", &num(fl(pdepth))), ("un", &un)])); }
    // how far the walls slope sideways over the whole depth
    let total = pdepth * tn;
    let fit = o.p.fit.unwrap_or(0.05).max(0.0);
    let rf = ft.dia / 2.0;
    let hop = data.job.safe.min(1.0);
    let sv = (dia * so / 100.0 * 0.25).min(0.3).max(0.05);
    let fpd = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(ft.pd);
    let conv = o.p.dir == "conv";
    let mkzs = |d: f64| -> Vec<f64> { let n = ((d / fpd) - 1e-9).ceil().max(1.0) as usize; (0..n).map(|i| -(d / n as f64) * (i as f64 + 1.0)).collect() };
    let fctx = |kind: &'static str, zs: Vec<f64>, rev: bool| OpCtx {
        kind, dia: ft.dia, so: ft.so, plunge: ft.plunge, feed: ft.feed, ramp: o.p.ramp, rev, helix: None, adapt: false, z0, sz, zs,
        tabs_on: false, ztab: 0.0, tab_w: 0.0, tab_n: 0.0, lead: 0.0, slow: 0.0, troch: None,
    };
    let ring_rev = !conv;
    let fdia = num(fl(ft.dia));
    let vtxt = format!("{} deg V-bit {} {}", num(if tool.angle != 0.0 { tool.angle } else { 60.0 }), num(fl(dia)), un);
    let ftxt = format!("flat {} {}", fdia, un);
    // V-bit rings: tip depth and the sideways position of the tool go together along the slope
    let mut rings: Vec<(Path, f64)> = Vec::new();
    if female {
        // the tool at offset d inside the outline has its tip d / tn deep, so the wall slopes at the cone's angle
        let mut cur = region.to_vec();
        let mut d = 0.0;
        loop {
            let next = (d + sv).min(total);
            if next - d < 1e-9 { break; }
            cur = off_raw(&cur, -(next - d) * S);
            d = next;
            let q = clean_paths(&cur);
            if q.is_empty() { break; }
            let z = (d / tn).min(pdepth);
            for p in q { rings.push((p, -z)); }
            if d >= total - 1e-9 { break; }
        }
    } else {
        // plug: the V-bit runs along the wall of the boss, deepest at the base of the boss
        let base = if fit > 0.0 { off(region, -fit * S) } else { region.to_vec() };
        let mut cur = base;
        let mut d = 0.0;
        loop {
            let z = pdepth - d / tn;
            if z < 0.02 || cur.is_empty() { break; }
            let q = clean_paths(&cur);
            if q.is_empty() { break; }
            for p in q { rings.push((p, -z)); }
            let step = sv.min(total - d);
            if step < 1e-6 { break; }
            cur = off_raw(&cur, -step * S);
            d += step;
        }
        // shallow rings first
        rings.reverse();
    }
    if rings.is_empty() { notes.push(tr_f("{pre}no V-bit toolpath: the shapes are too thin for this depth.", &[("pre", &pre)])); }

    if female {
        // 1. flat end mill clears the floor, up to where the walls begin
        let floor = off(region, -total * S);
        let zsf = mkzs(pdepth);
        let c = fctx("pocket", zsf.clone(), !conv);
        let mut jobs = mk_jobs(&c, &floor, &[], &[], rf);
        if jobs.is_empty() {
            notes.push(tr_f("{pre}the floor is too narrow for the flat end mill; the V-bit cuts all of it.", &[("pre", &pre)]));
        } else {
            select_tool(e, ts, ft, sz, &fdia, un);
            e.alt = true;
            e.op_comment(format!("Operation {}: {}, clear the floor, {}", k + 1, label, ftxt));
            for &z in &zsf { for j in jobs.iter_mut() { cut(e, &c, j, &[z], &[]); } }
            e.alt = false;
        }
        // 2. V-bit cuts the sloped walls
        select_tool(e, ts, tool, sz, &num(fl(dia)), un);
        e.op_comment(format!("Operation {}: {}, sloped walls, {}", k + 1, label, vtxt));
        emit_rings(e, &rings, ring_rev, z0, sz, hop, plunge, feed);
    } else {
        // 1. V-bit carves the sloped sides of the plug
        select_tool(e, ts, tool, sz, &num(fl(dia)), un);
        e.op_comment(format!("Operation {}: {}, sloped sides, {}", k + 1, label, vtxt));
        emit_rings(e, &rings, ring_rev, z0, sz, hop, plunge, feed);
        // 2. flat end mill cuts the plug out, through the stock
        let base = if fit > 0.0 { off(region, -fit * S) } else { region.to_vec() };
        let zso = mkzs(st.t);
        let c = fctx("outside", zso.clone(), conv);
        let mut jobs = mk_jobs(&c, &base, &[], &[], rf);
        if jobs.is_empty() { notes.push(tr_f("{pre}nothing to cut out.", &[("pre", &pre)])); }
        else {
            select_tool(e, ts, ft, sz, &fdia, un);
            e.alt = true;
            e.op_comment(format!("Operation {}: {}, cut out through the stock, {}", k + 1, label, ftxt));
            let guard: Vec<Path> = jobs.iter().filter(|j| !j.pocket || j.gen == 0).map(|j| j.p.clone()).collect();
            for j in jobs.iter_mut() { cut(e, &c, j, &zso, &guard); }
            e.alt = false;
            notes.push(tr_f("{pre}the plug is cut free of the stock: hold it down, and it is sanded flush after gluing.", &[("pre", &pre)]));
        }
    }
    Ok(true)
}
