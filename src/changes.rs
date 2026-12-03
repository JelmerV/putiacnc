//! What changed between two states of a project, in words: "Outer edge moved 10 mm right", "Pocket: depth 3 mm → 5 mm",
//! "Operations reordered". The undo history names its steps with it ("Resize rectangle", "Detach from Pocket") and shows what an
//! undo would change; the comparison with the saved file lists every change.
//!
//! Shapes have no stable id, so they are matched: shapes that are equal pair up first, then the ones in the same place in the list
//! (same count: by index; otherwise by order within what is left), and what is left over was added or removed. Operations and cutters
//! are matched by id.
use crate::i18n::{n_, tr, tr_dyn, tr_f, tr_n};
use crate::model::{LoopData, ProjectData};
use crate::objects;

/// Which part of the project a change is about (the comparison groups its list by it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Area { Shapes, Operations, Cutters, Stock, Other }

impl Area {
    pub fn title(self) -> &'static str {
        match self { Area::Shapes => tr("Shapes"), Area::Operations => tr("Operations"), Area::Cutters => tr("Cutters"), Area::Stock => tr("Stock and job"), Area::Other => tr("Other") }
    }
}

/// What happened to a shape.
#[derive(Clone, Debug, PartialEq)]
pub enum ShapeEdit {
    Added, Removed,
    /// Moved by this much (mm), size and outline unchanged.
    Moved([f64; 2]),
    /// Its size changed (mm, width and height before and after).
    Resized([f64; 2], [f64; 2]),
    /// Its outline changed some other way (points edited, turned, mirrored).
    Reshaped,
    Renamed(String),
    Hidden(bool), Locked(bool),
    /// Now cut by (true) or no longer cut by (false) the operation with this id.
    Attached(i64, bool),
    /// Put on another layer (its name).
    Layer(String),
    Grouped(bool),
    /// Its start point was placed (true) or taken away (false).
    Start(bool),
}

/// One change, with what the window needs to point at it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub area: Area,
    /// The sentence shown.
    pub text: String,
    /// The shape in the newer state (index into its `loops`), when the change is about one.
    pub shape: Option<usize>,
    /// The same shape in the older state.
    pub was: Option<usize>,
    /// The operation it is about, by id.
    pub op: Option<i64>,
    /// For a shape: what happened to it.
    pub edit: Option<ShapeEdit>,
    /// For an operation: the setting that changed (its key in the file), "" for the operation as a whole.
    pub setting: Option<&'static str>,
}

impl Change {
    fn new(area: Area, text: String) -> Self { Change { area, text, shape: None, was: None, op: None, edit: None, setting: None } }
}

fn mm(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let s = format!("{r:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn bbox(l: &LoopData) -> Option<[f64; 4]> { crate::shapes::bbox(l) }

/// The same outline moved by a whole number of micrometres, or `None`.
fn translation(a: &LoopData, b: &LoopData) -> Option<[i64; 2]> {
    if a.pts.len() != b.pts.len() || a.pts.len() < 2 { return None; }
    let (dx, dy) = (b.pts[0] - a.pts[0], b.pts[1] - a.pts[1]);
    a.pts.chunks_exact(2).zip(b.pts.chunks_exact(2)).all(|(p, q)| q[0] - p[0] == dx && q[1] - p[1] == dy).then_some([dx, dy])
}

/// Pairs of (older index, newer index); `None` on one side for a shape removed or added.
pub fn match_shapes(before: &[LoopData], after: &[LoopData]) -> Vec<(Option<usize>, Option<usize>)> {
    let (n, m) = (before.len(), after.len());
    if n == m { return (0..n).map(|i| (Some(i), Some(i))).collect(); }
    // common start and end, equal shapes in the same order
    let mut pre = 0;
    while pre < n && pre < m && before[pre] == after[pre] { pre += 1; }
    let mut suf = 0;
    while suf < n - pre && suf < m - pre && before[n - 1 - suf] == after[m - 1 - suf] { suf += 1; }
    let (b, a) = (&before[pre..n - suf], &after[pre..m - suf]);
    let mut out: Vec<(Option<usize>, Option<usize>)> = (0..pre).map(|i| (Some(i), Some(i))).collect();
    let middle: Vec<(Option<usize>, Option<usize>)> = if b.len() * a.len() <= 250_000 {
        // an edit-distance alignment of the middle: keeping a shape costs 0 when it is equal, 1 when it is the same kind (an edited shape),
        // and a shape of another kind is never kept as the same one
        let cost = |i: usize, j: usize| -> Option<u32> { if b[i] == a[j] { Some(0) } else if objects::shape_kind(&b[i]) == objects::shape_kind(&a[j]) && b[i].grp == a[j].grp { Some(1) } else { None } };
        let (bn, an) = (b.len(), a.len());
        let mut dp = vec![vec![0u32; an + 1]; bn + 1];
        for (i, row) in dp.iter_mut().enumerate() { row[0] = i as u32; }
        for j in 0..=an { dp[0][j] = j as u32; }
        for i in 1..=bn {
            for j in 1..=an {
                let mut v = dp[i - 1][j].min(dp[i][j - 1]) + 1;
                if let Some(c) = cost(i - 1, j - 1) { v = v.min(dp[i - 1][j - 1] + c); }
                dp[i][j] = v;
            }
        }
        let (mut i, mut j) = (bn, an);
        let mut rev = Vec::new();
        while i > 0 || j > 0 {
            if i > 0 && j > 0 && cost(i - 1, j - 1).is_some_and(|c| dp[i][j] == dp[i - 1][j - 1] + c) { rev.push((Some(pre + i - 1), Some(pre + j - 1))); i -= 1; j -= 1; }
            else if i > 0 && dp[i][j] == dp[i - 1][j] + 1 { rev.push((Some(pre + i - 1), None)); i -= 1; }
            else { rev.push((None, Some(pre + j - 1))); j -= 1; }
        }
        rev.reverse();
        rev
    } else {
        // too big to align: by position, the rest added or removed
        let k = b.len().min(a.len());
        let mut v: Vec<_> = (0..k).map(|i| (Some(pre + i), Some(pre + i))).collect();
        v.extend((k..b.len()).map(|i| (Some(pre + i), None)));
        v.extend((k..a.len()).map(|j| (None, Some(pre + j))));
        v
    };
    out.extend(middle);
    out.extend((0..suf).map(|k| (Some(n - suf + k), Some(m - suf + k))));
    out
}

fn layer_name(d: &ProjectData, l: &LoopData) -> String {
    let id = d.layer_of(l);
    d.all_layers().into_iter().find(|x| x.id == id).map(|x| x.name).unwrap_or_default()
}

fn shape_changes(before: &ProjectData, after: &ProjectData, out: &mut Vec<Change>) {
    for (bi, ai) in match_shapes(&before.loops, &after.loops) {
        let mut push = |edit: ShapeEdit, text: String| out.push(Change { area: Area::Shapes, text, shape: ai, was: bi, op: None, edit: Some(edit), setting: None });
        match (bi, ai) {
            (None, Some(j)) => push(ShapeEdit::Added, tr_f("{shape} added", &[("shape", &objects::shape_label(after, j))])),
            (Some(i), None) => push(ShapeEdit::Removed, tr_f("{shape} removed", &[("shape", &objects::shape_label(before, i))])),
            (Some(i), Some(j)) => {
                let (b, a) = (&before.loops[i], &after.loops[j]);
                if b == a { continue; }
                let name = objects::shape_label(after, j);
                if b.pts != a.pts || b.c != a.c {
                    if let Some([dx, dy]) = translation(b, a).filter(|_| b.c == a.c) {
                        let (dx, dy) = (dx as f64 / 1000.0, dy as f64 / 1000.0);
                        let mut parts = Vec::new();
                        if dx.abs() >= 0.0005 { parts.push(if dx > 0.0 { tr_f("{d} mm right", &[("d", &mm(dx))]) } else { tr_f("{d} mm left", &[("d", &mm(-dx))]) }); }
                        if dy.abs() >= 0.0005 { parts.push(if dy > 0.0 { tr_f("{d} mm up", &[("d", &mm(dy))]) } else { tr_f("{d} mm down", &[("d", &mm(-dy))]) }); }
                        push(ShapeEdit::Moved([dx, dy]), tr_f("{shape} moved {how}", &[("shape", &name), ("how", &parts.join(", "))]));
                    } else {
                        match (bbox(b), bbox(a)) {
                            (Some(p), Some(q)) if ((p[2] - p[0]) - (q[2] - q[0])).abs() > 1e-3 || ((p[3] - p[1]) - (q[3] - q[1])).abs() > 1e-3 => {
                                let (s0, s1) = ([p[2] - p[0], p[3] - p[1]], [q[2] - q[0], q[3] - q[1]]);
                                push(ShapeEdit::Resized(s0, s1), tr_f("{shape} resized from {w0} × {h0} mm to {w1} × {h1} mm", &[("shape", &name), ("w0", &mm(s0[0])), ("h0", &mm(s0[1])), ("w1", &mm(s1[0])), ("h1", &mm(s1[1]))]));
                            }
                            _ => push(ShapeEdit::Reshaped, tr_f("{shape} reshaped", &[("shape", &name)])),
                        }
                    }
                }
                if b.name.trim() != a.name.trim() {
                    let old = if b.name.trim().is_empty() { objects::shape_label(before, i) } else { b.name.trim().to_string() };
                    push(ShapeEdit::Renamed(old.clone()), if a.name.trim().is_empty() { tr_f("{old} lost its name", &[("old", &old)]) } else { tr_f("{old} renamed to {new}", &[("old", &old), ("new", &a.name.trim())]) });
                }
                if b.hide != a.hide { push(ShapeEdit::Hidden(a.hide), if a.hide { tr_f("{shape} hidden", &[("shape", &name)]) } else { tr_f("{shape} shown", &[("shape", &name)]) }); }
                if b.start != a.start {
                    push(ShapeEdit::Start(a.start.is_some()), if a.start.is_some() { tr_f("{shape}: start point moved", &[("shape", &name)]) } else { tr_f("{shape}: start point back to automatic", &[("shape", &name)]) });
                }
                if b.lock != a.lock { push(ShapeEdit::Locked(a.lock), if a.lock { tr_f("{shape} locked", &[("shape", &name)]) } else { tr_f("{shape} unlocked", &[("shape", &name)]) }); }
                for id in a.ops.iter().filter(|id| !b.ops.contains(id)) {
                    let op = objects::operation_name_of(after, *id).unwrap_or_default();
                    out.push(Change { area: Area::Shapes, text: tr_f("{shape} attached to {op}", &[("shape", &name), ("op", &op)]), shape: ai, was: bi, op: Some(*id), edit: Some(ShapeEdit::Attached(*id, true)), setting: None });
                }
                for id in b.ops.iter().filter(|id| !a.ops.contains(id)) {
                    // an operation that went away takes its shapes with it: that is said once, for the operation
                    if !after.ops.iter().any(|o| o.id == *id) { continue; }
                    let op = objects::operation_name_of(after, *id).unwrap_or_default();
                    out.push(Change { area: Area::Shapes, text: tr_f("{shape} detached from {op}", &[("shape", &name), ("op", &op)]), shape: ai, was: bi, op: Some(*id), edit: Some(ShapeEdit::Attached(*id, false)), setting: None });
                }
                let mut push = |edit: ShapeEdit, text: String| out.push(Change { area: Area::Shapes, text, shape: ai, was: bi, op: None, edit: Some(edit), setting: None });
                if before.layer_of(b) != after.layer_of(a) { let l = layer_name(after, a); push(ShapeEdit::Layer(l.clone()), tr_f("{shape} moved to layer {layer}", &[("shape", &name), ("layer", &l)])); }
                if b.ug.is_some() != a.ug.is_some() { push(ShapeEdit::Grouped(a.ug.is_some()), if a.ug.is_some() { tr_f("{shape} grouped", &[("shape", &name)]) } else { tr_f("{shape} ungrouped", &[("shape", &name)]) }); }
            }
            (None, None) => {}
        }
    }
}

/// The settings of an operation, by their key in the file: their name and how to write their value.
#[derive(Clone, Copy)]
enum Val { Len, Num, Pct, Flag, Text, Kind, Dir, Cutter }
const SETTINGS: &[(&str, &str, Val)] = &[
    ("type", n_("type"), Val::Kind), ("dir", n_("cut direction"), Val::Dir), ("depth", n_("depth"), Val::Len), ("passD", n_("pass depth"), Val::Len),
    ("tool", n_("cutter"), Val::Cutter), ("tool2", n_("second cutter"), Val::Cutter), ("rest", n_("corners cutter"), Val::Cutter),
    ("ramp", n_("ramp in"), Val::Flag), ("tabs", n_("holding tabs"), Val::Flag), ("tabN", n_("tab count"), Val::Num), ("tabW", n_("tab width"), Val::Len), ("tabH", n_("tab height"), Val::Len),
    ("tabPts", n_("tab positions"), Val::Text), ("air", n_("air cut"), Val::Flag), ("surf", n_("surfacing"), Val::Flag), ("leadR", n_("lead-in radius"), Val::Len),
    ("cornerSlow", n_("corner slowdown"), Val::Pct), ("corners", n_("corner relief"), Val::Text), ("helix", n_("helical entry"), Val::Flag), ("helixD", n_("helix diameter"), Val::Pct), ("helixA", n_("helix angle"), Val::Num),
    ("adaptive", n_("adaptive clearing"), Val::Flag), ("troch", n_("trochoidal clearing"), Val::Flag), ("wLeave", n_("stock to leave"), Val::Len), ("fit", n_("fit allowance"), Val::Len),
    ("flat", n_("flat depth"), Val::Len), ("flatPass", n_("clearing pass depth"), Val::Len), ("flatStock", n_("wall stock"), Val::Len), ("pause", n_("pause afterwards"), Val::Text), ("custom", n_("custom feeds and speeds"), Val::Text), ("custom2", n_("second cutter's feeds and speeds"), Val::Text),
    ("lift", n_("pen lift"), Val::Len), ("hatch", n_("hatching"), Val::Text), ("repeat", n_("repeats"), Val::Num), ("dwell", n_("dwell"), Val::Num), ("piece", n_("plug piece"), Val::Text),
    ("start", n_("start point"), Val::Text), ("preset", n_("preset"), Val::Text),
];

/// The name of an operation setting by its key in the file, translated ("depth").
pub fn setting_label(key: &str) -> String { SETTINGS.iter().find(|s| s.0 == key).map_or_else(|| tr("other settings").to_string(), |s| tr_dyn(s.1)) }

fn value_text(d: &ProjectData, how: Val, v: Option<&serde_json::Value>) -> String {
    use serde_json::Value;
    let Some(v) = v.filter(|v| !v.is_null()) else { return tr("none").to_string() };
    match (how, v) {
        (Val::Len, Value::Number(n)) => format!("{} mm", mm(n.as_f64().unwrap_or(0.0))),
        (Val::Pct, Value::Number(n)) => format!("{}%", mm(n.as_f64().unwrap_or(0.0))),
        (Val::Num, Value::Number(n)) => mm(n.as_f64().unwrap_or(0.0)),
        (Val::Flag, Value::Bool(b)) => if *b { tr("on").to_string() } else { tr("off").to_string() },
        (Val::Kind, Value::String(s)) => objects::op_kind_label(s),
        (Val::Dir, Value::String(s)) => if s == "conv" { tr("conventional").to_string() } else { tr("climb").to_string() },
        (Val::Cutter, Value::String(s)) => d.tools.iter().find(|t| t.id == *s).map_or_else(|| s.clone(), |t| t.name.replace('″', "\"")),
        (_, Value::String(s)) => s.clone(),
        (_, Value::Bool(b)) => if *b { tr("on").to_string() } else { tr("off").to_string() },
        (_, Value::Number(n)) => mm(n.as_f64().unwrap_or(0.0)),
        _ => tr("changed").to_string(),
    }
}

/// The keys of the operation settings that differ between two parameter sets, in the order of the settings list.
pub fn changed_settings(a: &crate::model::OpParams, b: &crate::model::OpParams) -> Vec<String> {
    let (ja, jb) = (serde_json::to_value(a).unwrap_or_default(), serde_json::to_value(b).unwrap_or_default());
    let (Some(oa), Some(ob)) = (ja.as_object(), jb.as_object()) else { return vec![] };
    let mut keys: Vec<&String> = oa.keys().chain(ob.keys()).filter(|k| oa.get(*k) != ob.get(*k)).collect();
    keys.sort_by_key(|k| (SETTINGS.iter().position(|s| s.0 == k.as_str()).unwrap_or(usize::MAX), k.to_string()));
    keys.dedup();
    keys.into_iter().cloned().collect()
}

fn op_changes(before: &ProjectData, after: &ProjectData, out: &mut Vec<Change>) {
    for o in &after.ops {
        let name = objects::operation_name(o);
        let Some(b) = before.ops.iter().find(|x| x.id == o.id) else {
            out.push(Change { op: Some(o.id), setting: Some(""), ..Change::new(Area::Operations, tr_f("{op} operation added", &[("op", &name)])) });
            continue;
        };
        if b.name.trim() != o.name.trim() {
            out.push(Change { op: Some(o.id), setting: Some("name"), ..Change::new(Area::Operations, tr_f("Operation {old} renamed to {new}", &[("old", &objects::operation_name(b)), ("new", &name)])) });
        }
        if b.p == o.p { continue; }
        let (ja, jb) = (serde_json::to_value(&b.p).unwrap_or_default(), serde_json::to_value(&o.p).unwrap_or_default());
        for key in changed_settings(&b.p, &o.p) {
            let entry = SETTINGS.iter().find(|s| s.0 == key);
            let (label, how) = entry.map_or_else(|| (tr("other settings").to_string(), Val::Text), |s| (tr_dyn(s.1), s.2));
            let (from, to) = (ja.get(&key), jb.get(&key));
            let text = match how {
                Val::Text => tr_f("{op}: {setting} changed", &[("op", &name), ("setting", &label)]),
                _ => tr_f("{op}: {setting} {from} → {to}", &[("op", &name), ("setting", &label), ("from", &value_text(before, how, from)), ("to", &value_text(after, how, to))]),
            };
            out.push(Change { op: Some(o.id), setting: Some(entry.map_or("", |s| s.0)), ..Change::new(Area::Operations, text) });
        }
    }
    for b in before.ops.iter().filter(|b| !after.ops.iter().any(|o| o.id == b.id)) {
        out.push(Change { op: Some(b.id), setting: Some(""), ..Change::new(Area::Operations, tr_f("{op} operation removed", &[("op", &objects::operation_name(b))])) });
    }
    // the order of the operations both states have
    let kept_b: Vec<i64> = before.ops.iter().map(|o| o.id).filter(|id| after.ops.iter().any(|o| o.id == *id)).collect();
    let kept_a: Vec<i64> = after.ops.iter().map(|o| o.id).filter(|id| before.ops.iter().any(|o| o.id == *id)).collect();
    if kept_a != kept_b {
        let order: Vec<String> = after.ops.iter().map(objects::operation_name).collect();
        out.push(Change::new(Area::Operations, tr_f("Operations reordered: {order}", &[("order", &order.join(" → "))])));
    }
}

fn tool_changes(before: &ProjectData, after: &ProjectData, out: &mut Vec<Change>) {
    let label = |t: &crate::model::Tool| if t.name.is_empty() { t.id.clone() } else { t.name.replace('″', "\"") };
    for t in &after.tools {
        match before.tools.iter().find(|x| x.id == t.id) {
            None => out.push(Change::new(Area::Cutters, tr_f("Cutter {name} added", &[("name", &label(t))]))),
            Some(b) if b != t => {
                let mut what = Vec::new();
                if b.dia != t.dia { what.push(tr_f("diameter {a} mm → {b} mm", &[("a", &mm(b.dia)), ("b", &mm(t.dia))])); }
                if b.feed != t.feed { what.push(tr_f("feed {a} → {b} mm/min", &[("a", &mm(b.feed)), ("b", &mm(t.feed))])); }
                if b.rpm != t.rpm { what.push(tr_f("speed {a} → {b} rpm", &[("a", &mm(b.rpm)), ("b", &mm(t.rpm))])); }
                if b.pd != t.pd { what.push(tr_f("pass depth {a} mm → {b} mm", &[("a", &mm(b.pd)), ("b", &mm(t.pd))])); }
                let text = if what.is_empty() { tr_f("Cutter {name} changed", &[("name", &label(t))]) } else { tr_f("Cutter {name}: {what}", &[("name", &label(t)), ("what", &what.join(", "))]) };
                out.push(Change::new(Area::Cutters, text));
            }
            _ => {}
        }
    }
    for b in before.tools.iter().filter(|b| !after.tools.iter().any(|t| t.id == b.id)) {
        out.push(Change::new(Area::Cutters, tr_f("Cutter {name} removed", &[("name", &label(b))])));
    }
}

fn other_changes(before: &ProjectData, after: &ProjectData, out: &mut Vec<Change>) {
    let (s0, s1) = (&before.stock, &after.stock);
    if s0.w != s1.w || s0.h != s1.h { out.push(Change { setting: Some("size"), ..Change::new(Area::Stock, tr_f("Stock size {w0} × {h0} mm → {w1} × {h1} mm", &[("w0", &mm(s0.w)), ("h0", &mm(s0.h)), ("w1", &mm(s1.w)), ("h1", &mm(s1.h))])) }); }
    if s0.t != s1.t { out.push(Change { setting: Some("thickness"), ..Change::new(Area::Stock, tr_f("Stock thickness {a} mm → {b} mm", &[("a", &mm(s0.t)), ("b", &mm(s1.t))])) }); }
    if s0.zr != s1.zr || s0.zm != s1.zm || s0.zh != s1.zh { out.push(Change { setting: Some("zero"), ..Change::new(Area::Stock, tr("Work zero moved").to_string()) }); }
    if s0.mat != s1.mat || s0.cut != s1.cut { out.push(Change { setting: Some("material"), ..Change::new(Area::Stock, tr("Stock material changed").to_string()) }); }
    if before.job != after.job { out.push(Change::new(Area::Stock, tr("Job settings changed (safe height, air cut, work offset)").to_string())); }
    if before.machine != after.machine { out.push(Change::new(Area::Stock, match &after.machine { Some(m) => tr_f("Machine: {name}", &[("name", &m.name)]), None => tr("Machine removed").to_string() })); }
    if before.clamps != after.clamps { out.push(Change::new(Area::Other, tr_n(after.clamps.len() as u64, "Clamps changed ({n} clamp)", "Clamps changed ({n} clamps)"))); }
    if before.layers != after.layers || before.active_layer != after.active_layer { out.push(Change::new(Area::Other, tr("Layers changed").to_string())); }
    if before.groups != after.groups && before.loops.len() == after.loops.len() { out.push(Change::new(Area::Other, tr("Imported drawings or texts changed").to_string())); }
    if before.relief != after.relief { out.push(Change::new(Area::Other, tr("3D model changed").to_string())); }
    if before.backdrop != after.backdrop { out.push(Change::new(Area::Other, tr("Backdrop picture changed").to_string())); }
    if before.notes != after.notes { out.push(Change::new(Area::Other, tr("Notes edited").to_string())); }
    if before.hidden_ops != after.hidden_ops { out.push(Change::new(Area::Other, tr("Operations shown in the 3D preview changed").to_string())); }
}

/// Every change from `before` to `after`, shapes first, then operations, cutters, stock and the rest.
pub fn diff(before: &ProjectData, after: &ProjectData) -> Vec<Change> {
    let mut out = Vec::new();
    if before.loops != after.loops { shape_changes(before, after, &mut out); }
    if before.ops != after.ops { op_changes(before, after, &mut out); }
    if before.tools != after.tools { tool_changes(before, after, &mut out); }
    other_changes(before, after, &mut out);
    out
}

/// "rectangle" for an unnamed shape (its kind in lower case), the name for a named one.
fn what(after_or_before: &ProjectData, i: usize) -> String {
    let l = &after_or_before.loops[i];
    let row = objects::shape_label(after_or_before, i);
    if l.name.trim().is_empty() && l.grp.is_none() && l.ug.is_none() { tr_dyn(objects::shape_kind(l)).to_lowercase() } else { row }
}

/// A short name for the step from `before` to `after`, as the undo history shows it: "Resize rectangle", "Detach from Pocket",
/// "Change Pocket depth", "Move 3 shapes".
pub fn label(before: &ProjectData, after: &ProjectData) -> String {
    let all = diff(before, after);
    label_of(before, after, &all)
}

/// `label` from changes already worked out.
pub fn label_of(before: &ProjectData, after: &ProjectData, all: &[Change]) -> String {
    if all.is_empty() { return tr("Edit").to_string(); }
    let shapes: Vec<&Change> = all.iter().filter(|c| c.edit.is_some()).collect();
    let is = |f: &dyn Fn(&ShapeEdit) -> bool| -> Vec<&Change> { shapes.iter().copied().filter(|c| c.edit.as_ref().is_some_and(f)).collect() };
    let count_or = |v: &[&Change], one: &dyn Fn(&Change) -> String, verb_n: &'static str, verb_one: &'static str| -> String {
        if v.len() == 1 { tr_f(verb_one, &[("what", &one(v[0]))]) } else { tr_f(verb_n, &[("n", &v.len())]) }
    };
    let ops_added: Vec<&Change> = all.iter().filter(|c| c.area == Area::Operations && c.setting == Some("") && after.ops.iter().any(|o| Some(o.id) == c.op) && !before.ops.iter().any(|o| Some(o.id) == c.op)).collect();
    let ops_removed: Vec<&Change> = all.iter().filter(|c| c.area == Area::Operations && c.setting == Some("") && !after.ops.iter().any(|o| Some(o.id) == c.op)).collect();
    let added = is(&|e| *e == ShapeEdit::Added);
    let removed = is(&|e| *e == ShapeEdit::Removed);
    if let [c] = ops_added.as_slice() {
        let name = c.op.and_then(|id| objects::operation_name_of(after, id)).unwrap_or_default();
        return tr_f("Add {op} operation", &[("op", &name)]);
    }
    if ops_added.len() > 1 { return tr_f("Add {n} operations", &[("n", &ops_added.len())]); }
    if let [c] = ops_removed.as_slice() {
        let name = c.op.and_then(|id| before.ops.iter().find(|o| o.id == id)).map(objects::operation_name).unwrap_or_default();
        return tr_f("Remove {op} operation", &[("op", &name)]);
    }
    if !added.is_empty() && removed.is_empty() {
        return count_or(&added, &|c| what(after, c.shape.unwrap_or(0)), n_("Add {n} shapes"), n_("Add {what}"));
    }
    if !removed.is_empty() && added.is_empty() {
        return count_or(&removed, &|c| what(before, c.was.unwrap_or(0)), n_("Delete {n} shapes"), n_("Delete {what}"));
    }
    if !added.is_empty() { return tr_f("Replace {n} shapes", &[("n", &removed.len().max(added.len()))]); }
    let geometry = is(&|e| matches!(e, ShapeEdit::Moved(_) | ShapeEdit::Resized(..) | ShapeEdit::Reshaped));
    if !geometry.is_empty() {
        let first = |c: &Change| what(after, c.shape.unwrap_or(0));
        if geometry.iter().all(|c| matches!(c.edit, Some(ShapeEdit::Moved(_)))) { return count_or(&geometry, &first, n_("Move {n} shapes"), n_("Move {what}")); }
        if geometry.iter().all(|c| matches!(c.edit, Some(ShapeEdit::Resized(..)))) { return count_or(&geometry, &first, n_("Resize {n} shapes"), n_("Resize {what}")); }
        return count_or(&geometry, &first, n_("Edit {n} shapes"), n_("Edit {what}"));
    }
    let attach = is(&|e| matches!(e, ShapeEdit::Attached(_, true)));
    let detach = is(&|e| matches!(e, ShapeEdit::Attached(_, false)));
    let op_of = |v: &[&Change]| -> Option<String> {
        let ids: std::collections::BTreeSet<i64> = v.iter().filter_map(|c| c.op).collect();
        (ids.len() == 1).then(|| ids.into_iter().next().and_then(|id| objects::operation_name_of(after, id))).flatten()
    };
    if !detach.is_empty() && attach.is_empty() {
        return match op_of(&detach) { Some(op) => tr_f("Detach from {op}", &[("op", &op)]), None => tr("Detach from operations").to_string() };
    }
    if !attach.is_empty() && detach.is_empty() {
        return match op_of(&attach) { Some(op) => tr_f("Attach to {op}", &[("op", &op)]), None => tr("Attach to operations").to_string() };
    }
    if !attach.is_empty() { return tr("Change operation shapes").to_string(); }
    if let Some(c) = shapes.iter().find(|c| matches!(c.edit, Some(ShapeEdit::Renamed(_)))) {
        let new = c.shape.map(|i| objects::shape_label(after, i)).unwrap_or_default();
        return tr_f("Rename to {name}", &[("name", &new)]);
    }
    let first = |c: &Change| what(after, c.shape.unwrap_or(0));
    if let Some(c) = shapes.iter().find(|c| matches!(c.edit, Some(ShapeEdit::Start(_)))) {
        return if c.edit == Some(ShapeEdit::Start(true)) { tr_f("Move start point of {what}", &[("what", &first(c))]) } else { tr_f("Reset start point of {what}", &[("what", &first(c))]) };
    }
    let hid = is(&|e| *e == ShapeEdit::Hidden(true));
    if !hid.is_empty() { return count_or(&hid, &first, n_("Hide {n} shapes"), n_("Hide {what}")); }
    let shown = is(&|e| *e == ShapeEdit::Hidden(false));
    if !shown.is_empty() { return count_or(&shown, &first, n_("Show {n} shapes"), n_("Show {what}")); }
    let locked = is(&|e| *e == ShapeEdit::Locked(true));
    if !locked.is_empty() { return count_or(&locked, &first, n_("Lock {n} shapes"), n_("Lock {what}")); }
    let unlocked = is(&|e| *e == ShapeEdit::Locked(false));
    if !unlocked.is_empty() { return count_or(&unlocked, &first, n_("Unlock {n} shapes"), n_("Unlock {what}")); }
    if let Some(ShapeEdit::Layer(l)) = shapes.iter().find_map(|c| c.edit.clone().filter(|e| matches!(e, ShapeEdit::Layer(_)))) { return tr_f("Move to layer {layer}", &[("layer", &l)]); }
    if shapes.iter().any(|c| c.edit == Some(ShapeEdit::Grouped(true))) { return tr("Group").to_string(); }
    if shapes.iter().any(|c| c.edit == Some(ShapeEdit::Grouped(false))) { return tr("Ungroup").to_string(); }
    // operation settings
    let settings: Vec<&Change> = all.iter().filter(|c| c.area == Area::Operations && c.setting.is_some_and(|s| !s.is_empty() && s != "name")).collect();
    if !settings.is_empty() {
        let ops: std::collections::BTreeSet<i64> = settings.iter().filter_map(|c| c.op).collect();
        let keys: std::collections::BTreeSet<&str> = settings.iter().filter_map(|c| c.setting).collect();
        let key = keys.iter().next().copied().unwrap_or("");
        let setting = setting_label(key);
        return match (ops.len(), keys.len()) {
            (1, 1) => tr_f("Change {op} {setting}", &[("op", &ops.iter().next().and_then(|id| objects::operation_name_of(after, *id)).unwrap_or_default()), ("setting", &setting)]),
            (1, _) => tr_f("Change {op} settings", &[("op", &ops.iter().next().and_then(|id| objects::operation_name_of(after, *id)).unwrap_or_default())]),
            (n, 1) => tr_f("Change {setting} of {n} operations", &[("setting", &setting), ("n", &n)]),
            (n, _) => tr_f("Change settings of {n} operations", &[("n", &n)]),
        };
    }
    if let Some(c) = all.iter().find(|c| c.setting == Some("name")) { let _ = c; return tr("Rename operation").to_string(); }
    if all.iter().any(|c| c.area == Area::Operations) { return tr("Reorder operations").to_string(); }
    if all.iter().any(|c| c.area == Area::Cutters) { return tr("Change cutters").to_string(); }
    if let Some(c) = all.iter().find(|c| c.area == Area::Stock) {
        return match c.setting { Some("size") => tr("Change stock size"), Some("thickness") => tr("Change stock thickness"), Some("zero") => tr("Move work zero"), Some("material") => tr("Change stock material"), _ => tr("Change job settings") }.to_string();
    }
    all[0].text.clone()
}

/// The changes counted in one line, for the top of the comparison: "2 shapes moved, 1 shape added, 3 operation settings, operations
/// reordered, 1 cutter". Empty when there is no change.
pub fn summary(all: &[Change]) -> String {
    let count = |f: &dyn Fn(&Change) -> bool| all.iter().filter(|c| f(c)).count();
    let shape = |e: &dyn Fn(&ShapeEdit) -> bool| count(&|c| c.edit.as_ref().is_some_and(e));
    let mut parts = Vec::new();
    let mut add = |n: usize, one: &'static str, many: &'static str| if n > 0 { parts.push(tr_n(n as u64, one, many)); };
    add(shape(&|e| matches!(e, ShapeEdit::Moved(_))), n_("{n} shape moved"), n_("{n} shapes moved"));
    add(shape(&|e| matches!(e, ShapeEdit::Resized(..) | ShapeEdit::Reshaped)), n_("{n} shape reshaped"), n_("{n} shapes reshaped"));
    add(shape(&|e| *e == ShapeEdit::Added), n_("{n} shape added"), n_("{n} shapes added"));
    add(shape(&|e| *e == ShapeEdit::Removed), n_("{n} shape removed"), n_("{n} shapes removed"));
    add(shape(&|e| !matches!(e, ShapeEdit::Moved(_) | ShapeEdit::Resized(..) | ShapeEdit::Reshaped | ShapeEdit::Added | ShapeEdit::Removed)), n_("{n} other shape change"), n_("{n} other shape changes"));
    add(count(&|c| c.area == Area::Operations && c.setting == Some("depth")), n_("{n} depth changed"), n_("{n} depths changed"));
    add(count(&|c| c.area == Area::Operations && matches!(c.setting, Some("tool" | "tool2" | "rest"))), n_("{n} cutter changed"), n_("{n} cutters changed"));
    add(count(&|c| c.area == Area::Operations && c.setting == Some("")), n_("{n} operation added or removed"), n_("{n} operations added or removed"));
    add(count(&|c| c.area == Area::Operations && c.setting.is_some_and(|s| !matches!(s, "" | "depth" | "tool" | "tool2" | "rest"))), n_("{n} other operation setting"), n_("{n} other operation settings"));
    add(count(&|c| c.area == Area::Operations && c.setting.is_none()), n_("operations reordered"), n_("operations reordered"));
    add(count(&|c| c.area == Area::Cutters), n_("{n} cutter edited"), n_("{n} cutters edited"));
    add(count(&|c| matches!(c.area, Area::Stock | Area::Other)), n_("{n} stock or job change"), n_("{n} stock or job changes"));
    parts.join(", ")
}

/// The shapes of `after` that a step back to `before` would change (moved, reshaped, renamed, attached...), plus the shapes of `before`
/// that it would bring back. Used to emphasise them on the canvas while the pointer is over a history step.
pub fn affected(before: &ProjectData, after: &ProjectData) -> (Vec<usize>, Vec<usize>) {
    let (mut now, mut back) = (Vec::new(), Vec::new());
    if before.loops == after.loops { return (now, back); }
    for (b, a) in match_shapes(&before.loops, &after.loops) {
        match (b, a) {
            (Some(i), Some(j)) if before.loops[i] != after.loops[j] => { now.push(j); back.push(i); }
            (Some(i), None) => back.push(i),
            (None, Some(j)) => now.push(j),
            _ => {}
        }
    }
    (now, back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    fn project() -> ProjectData {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0), shapes::new_circle([90.0, 10.0], 2.0, 0)];
        d
    }

    fn with_pocket(d: &mut ProjectData, sel: &[usize]) -> i64 {
        shapes::add_operation(d, &sel.iter().copied().collect(), "pocket");
        d.act
    }

    #[test]
    fn steps_are_named_by_what_they_did() {
        let d = project();
        let mut e = d.clone();
        shapes::translate(&mut e.loops[0], 10.0, -2.5);
        assert_eq!(label(&d, &e), "Move rectangle");
        let ch = diff(&d, &e);
        assert_eq!(ch.len(), 1);
        assert_eq!(ch[0].text, "Rectangle 1 moved 10 mm right, 2.5 mm down");
        assert_eq!((ch[0].shape, ch[0].was), (Some(0), Some(0)));

        let mut e = d.clone();
        e.loops[0] = shapes::new_rect([0.0, 0.0], [120.0, 60.0], 0.0, 0);
        assert_eq!(label(&d, &e), "Resize rectangle");
        assert!(diff(&d, &e)[0].text.contains("from 100 × 60 mm to 120 × 60 mm"), "{:?}", diff(&d, &e));

        let mut e = d.clone();
        e.loops[0].name = "Outer edge".into();
        assert_eq!(label(&d, &e), "Rename to Outer edge");
        let mut f = e.clone();
        shapes::translate(&mut f.loops[0], 0.0, 1.0);
        assert_eq!(label(&e, &f), "Move Outer edge", "a named shape is called by its name");

        let mut e = d.clone();
        e.loops.remove(1);
        assert_eq!(label(&d, &e), "Delete circle");
        let ch = diff(&d, &e);
        assert_eq!(ch.len(), 1, "the circle after it is matched, not changed: {ch:?}");
        assert_eq!(ch[0].text, "Circle 1 removed");
        let mut e = d.clone();
        e.loops.push(shapes::new_point([5.0, 5.0], 0));
        assert_eq!(label(&d, &e), "Add point");
        let mut e = d.clone();
        for l in &mut e.loops[1..] { shapes::translate(l, 1.0, 0.0); }
        assert_eq!(label(&d, &e), "Move 2 shapes");
        let mut e = d.clone();
        e.loops[0].start = Some(0.4);
        assert_eq!(label(&d, &e), "Move start point of rectangle");
        assert_eq!(label(&e, &d), "Reset start point of rectangle");
    }

    #[test]
    fn operations_and_their_shapes_are_named() {
        let d = project();
        let mut e = d.clone();
        let id = with_pocket(&mut e, &[1, 2]);
        assert_eq!(label(&d, &e), "Add Pocket operation");
        let mut f = e.clone();
        shapes::edit_operation_shapes(&mut f, &[1].into_iter().collect(), id, shapes::Membership::Remove);
        assert_eq!(label(&e, &f), "Detach from Pocket");
        assert_eq!(diff(&e, &f)[0].text, "Circle 1 detached from Pocket");
        let mut g = e.clone();
        g.ops[0].p.depth = 5.0;
        assert_eq!(label(&e, &g), "Change Pocket depth");
        assert!(diff(&e, &g)[0].text.ends_with("depth 3 mm → 5 mm"), "{:?}", diff(&e, &g));
        let mut h = e.clone();
        shapes::remove_operation(&mut h, id);
        assert_eq!(label(&e, &h), "Remove Pocket operation");
        assert_eq!(diff(&e, &h).len(), 1, "the shapes leaving with it are not listed again: {:?}", diff(&e, &h));
        let mut s = d.clone();
        s.stock.t += 1.5;
        assert_eq!(label(&d, &s), "Change stock thickness");
    }

    #[test]
    fn several_operations_and_reordering_are_named() {
        let mut d = project();
        with_pocket(&mut d, &[1]);
        shapes::add_operation(&mut d, &[0].into_iter().collect(), "outside");
        let mut e = d.clone();
        for o in &mut e.ops { o.p.depth = 7.0; }
        assert_eq!(label(&d, &e), "Change depth of 2 operations");
        let mut r = d.clone();
        r.ops.swap(0, 1);
        assert_eq!(label(&d, &r), "Reorder operations");
        assert!(diff(&d, &r)[0].text.starts_with("Operations reordered: "));
    }

    #[test]
    fn the_summary_counts_what_changed() {
        let mut d = project();
        with_pocket(&mut d, &[1]);
        let mut e = d.clone();
        shapes::translate(&mut e.loops[0], 5.0, 0.0);
        shapes::translate(&mut e.loops[2], 5.0, 0.0);
        e.ops[0].p.depth += 1.0;
        let other = e.tools.iter().find(|t| t.id != e.ops[0].p.tool).map(|t| t.id.clone());
        if let Some(t) = other { e.ops[0].p.tool = t; }
        let s = summary(&diff(&d, &e));
        assert!(s.starts_with("2 shapes moved, 1 depth changed"), "{s}");
        assert_eq!(summary(&[]), "");
    }

    #[test]
    fn shapes_inserted_in_the_middle_are_matched_by_alignment() {
        let d = project();
        let mut e = d.clone();
        e.loops.insert(1, shapes::new_point([1.0, 1.0], 0));
        shapes::translate(&mut e.loops[3], 5.0, 0.0);
        let m = match_shapes(&d.loops, &e.loops);
        assert_eq!(m, vec![(Some(0), Some(0)), (None, Some(1)), (Some(1), Some(2)), (Some(2), Some(3))]);
        let (now, back) = affected(&d, &e);
        assert_eq!((now, back), (vec![1, 3], vec![2]));
    }
}
