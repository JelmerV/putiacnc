//! 3D relief operation: roughing layers, finishing lines (X, Y or both) and detail rest machining.
use crate::i18n::tr_f;
use crate::model::*;
use super::super::emit::{select_tool, Em, ToolSt};
use super::super::{air_lift, custom_tool, num, to_fixed, ToolGeo};

/// Stock left for the finishing pass after roughing a relief, mm.
const RELIEF_LEAVE: f64 = 0.3;

/// A 3D relief: the roughing tool clears the bulk in layers, the finishing tool follows the surface.
/// How deep a relief operation cuts: what was typed in, or else the model's height at its current size
/// (never more than the stock is thick).
pub fn relief_depth(data: &ProjectData, p: &crate::model::OpParams) -> f64 {
    match (&data.relief, p.d_man) {
        (Some(r), false) => ((r.zmax * r.scale).max(0.1)).min(data.stock.t),
        _ => p.depth,
    }
}

pub(in crate::toolpath) fn relief_op(e: &mut Em, ts: &mut ToolSt, notes: &mut Vec<String>, data: &ProjectData, machine: &Machine, o: &Operation, k: usize, sz_init: f64) -> Result<(), String> {
    use crate::relief::{finish_lines, Cleared, Field, Footprint, Rough};
    let pre = format!("Op {}: ", k + 1);
    let un = if e.imp { "in" } else { "mm" };
    let ku = e.ku;
    let Some(rel) = &data.relief else { return Err(tr_f("Operation {n}: import a 3D model first (File menu, Import 3D Model)", &[("n", &(k + 1))])); };
    let depth = relief_depth(data, &o.p);
    let tool_opt = data.tools.iter().find(|t| t.id == o.p.tool);
    let rough = if o.p.r_off { None } else { o.p.tool2.as_deref().and_then(|id| data.tools.iter().find(|t| t.id == id)) };
    if o.p.r_off && o.p.f_off { return Err(tr_f("Operation {n}: roughing and finishing are both switched off, so there is nothing to cut", &[("n", &(k + 1))])); }
    if !(depth > 0.0) { return Err(tr_f("Operation {n}: check the depth", &[("n", &(k + 1))])); }
    // the finishing tool is only needed when finishing; without it the roughing tool sets the margins
    let tool = match (tool_opt, o.p.f_off) {
        (Some(t), _) => t,
        (None, true) => rough.ok_or_else(|| tr_f("Operation {n}: choose a roughing tool", &[("n", &(k + 1))]))?,
        (None, false) => return Err(tr_f("Operation {n}: choose a finishing tool (Manage… to create one)", &[("n", &(k + 1))])),
    };
    if !o.p.f_off && !(tool.dia > 0.0 && tool.so > 0.0 && tool.feed > 0.0 && tool.plunge > 0.0) { return Err(tr_f("Operation {n}: check the finishing tool's values", &[("n", &(k + 1))])); }
    // custom feeds and speeds: the finishing tool's are `custom`, the roughing tool's `custom2` (the stepovers have their own fields)
    let (tool_own, rough_own);
    let tool = match &o.p.custom { Some(cf) if !o.p.f_off => { tool_own = custom_tool(cf, tool, machine, notes, &pre, "finishing"); &tool_own } _ => tool };
    let rough = match (&o.p.custom2, rough) { (Some(cf), Some(rt)) => { rough_own = custom_tool(cf, rt, machine, notes, &pre, "roughing"); Some(&rough_own) } (_, r) => r };
    let leave = o.p.r_leave.unwrap_or(RELIEF_LEAVE).clamp(0.0, 5.0);
    let z0 = if o.p.air || data.job.air { air_lift(o.p.depth) } else { 0.0 };
    let sz = data.job.safe + z0;
    let hop = data.job.safe.min(1.0);
    let st = &data.stock;
    if depth > st.t + 1e-6 { notes.push(tr_f("⚠ {pre}depth exceeds stock thickness.", &[("pre", &pre)])); }
    let (mw, mh) = rel.size();
    if rel.x < -1e-6 || rel.y < -1e-6 || rel.x + mw > st.w + 1e-6 || rel.y + mh > st.h + 1e-6 {
        notes.push(tr_f("⚠ {pre}the model ({mw} x {mh} mm) extends beyond the stock.", &[("pre", &pre), ("mw", &format!("{:.0}", mw)), ("mh", &format!("{:.0}", mh))]));
    }
    let fgeo = ToolGeo::new(tool);
    let rmax = tool.dia / 2.0 + 0.2;
    let rmax = rough.map_or(rmax, |r| rmax.max(r.dia / 2.0 + 0.2));
    // (the roughing plan's footprint is a little wider than its cutter, to cover the rounding of its coarse grid)
    let f = Field::new(rel, depth, rmax + 1.0 + rough.map_or(0.0, |r| 0.8 * r.dia / 6.0));
    let g = f.g;
    let dec = if e.imp { 4 } else { 3 };
    let fnum = move |v: f64| num(to_fixed(v / ku, dec));

    // 1. roughing with the second tool
    let mut layers = 0usize;
    // how far out from the model the roughing cutter's edge reaches (mm): the finishing lines must reach as far, or a ledge is left around the pocket
    let mut rough_reach = 0.0f64;
    if let Some(rt) = rough {
        if !(rt.dia > 0.0 && rt.so > 0.0 && rt.feed > 0.0 && rt.plunge > 0.0 && rt.pd > 0.0) { return Err(tr_f("Operation {n}: check the roughing tool's values", &[("n", &(k + 1))])); }
        let rg = ToolGeo::new(rt);
        let kc = ((rt.dia / 6.0 / g).round() as usize).max(1);
        // the plan reaches as far out as the cutter, plus the extra width of its footprint, so a cell at its edge is not blocked by the model's rim
        let margin = (((rt.dia / 2.0 + 0.2 + 0.7 * kc as f64 * g) / g).ceil() as usize).min(f.pad);
        // no further out than the finishing tool cleans (its edge at the end of its lines), so the roughing does not cut more than is finished
        let margin = if o.p.f_off { margin } else {
            let allowed = (tool.dia + 0.2 - rt.dia / 2.0).max(0.0) + 0.2 + 0.7 * kc as f64 * g;
            margin.min((allowed / g).ceil() as usize)
        };
        rough_reach = margin as f64 * g + rt.dia / 2.0;
        let rp = Rough::new(&f, kc, rt.dia / 2.0, leave as f32, |rho| rg.rise(rho), margin);
        let range = -(rp.min_t as f64);
        if range > 1e-6 {
            let pdr = o.p.pass_depth.filter(|v| *v > 0.0).unwrap_or(rt.pd);
            let n = ((range / pdr) - 1e-9).ceil().max(1.0) as usize;
            let dz = range / n as f64;
            let rstep = ((rt.dia * o.p.r_so.filter(|v| *v > 0.0).unwrap_or(rt.so) / 100.0 / rp.gc).round() as usize).max(1);
            select_tool(e, ts, rt, sz, &fnum(rt.dia), un);
            e.alt = true;
            e.op_comment(format!("Operation {}: relief, roughing in {} layers, {} {} {}, leaving {} {}", k + 1, n, rg.shape.label(), fnum(rt.dia), un, fnum(leave), un));
            let mut first = true;
            let (rr, rise) = (rt.dia / 2.0, |rho: f64| rg.rise(rho));
            let mut cleared = Cleared::new(&rp);
            for li in 0..n {
                let z = -dz * (li as f64 + 1.0);
                e.pn = li + 1;
                // rows, zigzag: left to right, then right to left
                let mut segs: Vec<([f64; 2], [f64; 2])> = Vec::new();
                let mut ltr = true;
                let mut cj = 0;
                while cj < rp.ny {
                    let runs = rp.runs(cj, z as f32);
                    let y = rp.y(cj);
                    let mut row: Vec<([f64; 2], [f64; 2])> = runs.iter().map(|&(a, b)| ([rp.x(a), y], [rp.x(b), y])).collect();
                    if !ltr { row.reverse(); row = row.into_iter().map(|(a, b)| (b, a)).collect(); }
                    if !row.is_empty() { ltr = !ltr; }
                    segs.extend(row);
                    cj += rstep;
                }
                // The rows leave scallops where the cleared area ends along them (the round cutter's end between two rows), so the
                // ends of the runs of every row are followed once more, row after row, which cuts those walls straight.
                for left in [true, false] {
                    let mut before: Vec<[f64; 2]> = Vec::new();
                    for cj in 0..rp.ny {
                        let y = rp.y(cj);
                        let runs = rp.runs(cj, z as f32);
                        // only the outer wall: the first start and the last end of the row
                        let now: Vec<[f64; 2]> = if left { runs.first().map(|&(a, _)| [rp.x(a), y]) } else { runs.last().map(|&(_, b)| [rp.x(b), y]) }.into_iter().collect();
                        for pt in &now {
                            let near = before.iter().filter(|q| (q[0] - pt[0]).abs() <= 2.0 * rp.gc + 1e-6).min_by(|p, q| (p[0] - pt[0]).abs().total_cmp(&(q[0] - pt[0]).abs()));
                            if let Some(q) = near { if rp.open_line(*q, *pt, z as f32) { segs.push((*q, *pt)); } }
                        }
                        before = now;
                    }
                }
                let mut prev: Option<[f64; 2]> = None;
                for (a, b) in segs {
                    let linked = prev.is_some_and(|p| (p[0] - a[0]).hypot(p[1] - a[1]) < 3.0 * rt.dia && rp.open_line(p, a, z as f32));
                    if linked {
                        if let Some(p) = prev { cleared.cut(p, a, z, rr, &rise); }
                        e.feed(Some(a[0]), Some(a[1]), Some(z0 + z), rt.feed);
                    } else {
                        e.rapid(None, None, Some(if first { sz } else { z0 + hop }));
                        e.rapid(Some(a[0]), Some(a[1]), None);
                        // down in a rapid move only to just above the highest stock under the cutter: the layers above leave ledges
                        // beside the high parts of the model, and a start next to one is under the cutter's edge
                        let drop = (cleared.tip_height(a, rr, &rise).max(z) + 0.3).min(hop);
                        e.rapid(None, None, Some(z0 + drop));
                        e.feed(None, None, Some(z0 + z), rt.plunge);
                    }
                    first = false;
                    cleared.cut(a, b, z, rr, &rise);
                    e.feed(Some(b[0]), Some(b[1]), Some(z0 + z), rt.feed);
                    prev = Some(b);
                }
            }
            e.rapid(None, None, Some(sz));
            e.alt = false;
            layers = n;
        } else {
            notes.push(tr_f("{pre}nothing to rough: the model is flat.", &[("pre", &pre)]));
        }
    } else if !o.p.r_off {
        notes.push(tr_f("{pre}no roughing tool chosen: the finishing tool cuts everything (slow, and hard on the tool). Pick a flat end mill as the roughing tool.", &[("pre", &pre)]));
    }

    let mut nlines = 0usize;
    if !o.p.f_off {
        // 2. finishing with the main tool, lines along X following the surface
        let fp = Footprint::new(g, tool.dia / 2.0, |rho| fgeo.rise(rho));
        let fso = o.p.f_so.filter(|v| *v > 0.0).unwrap_or(tool.so);
        let step = ((tool.dia * fso / 100.0 / g).round() as usize).max(1);
        if step as f64 * g > tool.dia * fso / 100.0 * 1.6 { notes.push(tr_f("{pre}the model's resolution ({v} {un}) limits the finishing line spacing; re-import it finer for a smoother surface.", &[("pre", &pre), ("v", &fnum(g)), ("un", &un)])); }
        let margin = (((tool.dia / 2.0 + 0.2) / g).ceil() as usize).max(((rough_reach - (2.0 * (tool.dia / 2.0) * leave - leave * leave).max(0.0).sqrt().min(tool.dia / 2.0)) / g).ceil().max(0.0) as usize).min(f.pad);
        // the lines along X, along Y (the surface turned, and the lines turned back), or both, X first
        let dir = o.p.f_dir.as_deref().unwrap_or("x");
        let mut sets: Vec<Vec<Vec<[f64; 3]>>> = Vec::new();
        if dir != "y" { sets.push(finish_lines(&f, &fp, margin, step, 0.01)); }
        if dir == "y" || dir == "xy" {
            let ft = f.transposed();
            let mut ls = finish_lines(&ft, &fp, margin, step, 0.01);
            for l in ls.iter_mut() { for p in l.iter_mut() { *p = [p[1], p[0], p[2]]; } }
            sets.push(ls);
        }
        nlines = sets.iter().map(|s| s.len()).sum();
        select_tool(e, ts, tool, sz, &fnum(tool.dia), un);
        e.op_comment(format!("Operation {}: relief, finishing, {} {} {}, lines {} {} apart", k + 1, fgeo.shape.label(), fnum(tool.dia), un, fnum(step as f64 * g), un));
        let mut count = 0usize;
        for (si, lines) in sets.iter().enumerate() {
            if si == 1 { e.op_comment(format!("Operation {}: relief, finishing, second direction", k + 1)); }
            for (li, line) in lines.iter().enumerate() {
                let pts: Vec<[f64; 3]> = if li % 2 == 1 { line.iter().rev().copied().collect() } else { line.clone() };
                count += 1;
                e.pn = layers + count;
                let a = pts[0];
                if li == 0 {
                    // the first line of a direction: up, across to its start, down (the end of the last line is far away)
                    e.rapid(None, None, Some(if si == 0 { sz } else { z0 + hop }));
                    e.rapid(Some(a[0]), Some(a[1]), None);
                    e.rapid(None, None, Some(z0 + hop));
                    e.feed(None, None, Some(z0 + a[2]), tool.plunge);
                } else {
                    e.feed(Some(a[0]), Some(a[1]), Some(z0 + a[2]), tool.feed);
                }
                for p in &pts[1..] { e.feed(Some(p[0]), Some(p[1]), Some(z0 + p[2]), tool.feed); }
            }
        }
        e.rapid(None, None, Some(sz));
        if dir == "xy" { notes.push(tr_f("{pre}finishing in both directions takes twice as long; the second pass evens out the ridges the first one leaves between its lines.", &[("pre", &pre)])); }
        if tool.shape == "flat" { notes.push(tr_f("{pre}a flat end mill as the finishing tool leaves a stepped surface; use a ball nose.", &[("pre", &pre)])); }
    }
    // 3. detail: a smaller ball finishes only what the finishing ball could not reach
    let detail = if o.p.f_off { None } else { o.p.detail_tool().and_then(|id| data.tools.iter().find(|t| t.id == id)) };
    if let Some(dt) = detail {
        if !(dt.dia > 0.0 && dt.so > 0.0 && dt.feed > 0.0 && dt.plunge > 0.0) { return Err(tr_f("Operation {n}: check the detail tool's values", &[("n", &(k + 1))])); }
        let dgeo = ToolGeo::new(dt);
        if dt.dia >= tool.dia {
            notes.push(tr_f("{pre}the detail tool ({v} {un}) is not smaller than the finishing tool ({v2} {un2}): choose a smaller ball nose.", &[("pre", &pre), ("v", &fnum(dt.dia)), ("un", &un), ("v2", &fnum(tool.dia)), ("un2", &un)]));
        } else {
            use crate::relief::{dilate, leftover_mask, detail_lines};
            let big = Footprint::new(g, tool.dia / 2.0, |rho| fgeo.rise(rho));
            let bm = (((tool.dia / 2.0 + 0.2) / g).ceil() as usize).min(f.pad);
            let mask = leftover_mask(&f, &big, bm, 0.05);
            let total = ((f.nx - 2 * f.pad) * (f.ny - 2 * f.pad)).max(1);
            let left = mask.iter().filter(|v| **v).count();
            if left == 0 {
                notes.push(tr_f("{pre}the finishing tool reaches the whole surface: the detail tool is not needed.", &[("pre", &pre)]));
            } else {
                let rc = ((dt.dia / 2.0 / g).ceil() as usize).max(1);
                let need = dilate(&mask, f.nx, f.ny, rc);
                let small = Footprint::new(g, dt.dia / 2.0, |rho| dgeo.rise(rho));
                let dso = o.p.d_so.filter(|v| *v > 0.0).unwrap_or(dt.so);
                let step = ((dt.dia * dso / 100.0 / g).round() as usize).max(1);
                let rows = detail_lines(&f, &small, &need, step, 2 * rc, 0.01);
                select_tool(e, ts, dt, sz, &fnum(dt.dia), un);
                e.det = true;
                e.op_comment(format!("Operation {}: relief, detail, {} {} {}, lines {} {} apart", k + 1, dgeo.shape.label(), fnum(dt.dia), un, fnum(step as f64 * g), un));
                let mut n = 0usize;
                let mut first = true;
                for (ri, row) in rows.iter().enumerate() {
                    let row: Vec<&Vec<[f64; 3]>> = if ri % 2 == 1 { row.iter().rev().collect() } else { row.iter().collect() };
                    for seg in row {
                        let pts: Vec<[f64; 3]> = if ri % 2 == 1 { seg.iter().rev().copied().collect() } else { seg.clone() };
                        n += 1;
                        e.pn = layers + nlines + n;
                        let a = pts[0];
                        e.rapid(None, None, Some(if first { sz } else { z0 + hop }));
                        e.rapid(Some(a[0]), Some(a[1]), None);
                        e.feed(None, None, Some(z0 + a[2]), dt.plunge);
                        first = false;
                        for p in &pts[1..] { e.feed(Some(p[0]), Some(p[1]), Some(z0 + p[2]), dt.feed); }
                    }
                }
                e.rapid(None, None, Some(sz));
                e.det = false;
                notes.push(tr_f("{pre}the detail tool finishes the {pct}% of the surface the finishing tool could not reach.", &[("pre", &pre), ("pct", &format!("{:.0}", 100.0 * left as f64 / total as f64))]));
            }
        }
    }
    let _ = sz_init;
    Ok(())
}
