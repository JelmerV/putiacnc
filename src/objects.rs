//! The names of things as the user sees them, and the object list of the left panel.
//!
//! A shape can carry a name the user gave it ("Outer edge", "Mounting holes", "Lettering"). The object list shows one row per thing a
//! click picks as one (a shape, a placed text, a user group; `selection::unit_of`), with its name, what it is and the operations that cut
//! it, and filters the rows by words typed in its search box. Hiding and locking a row sets the flags on every shape of it.
use crate::i18n::{n_, tr, tr_dyn, tr_f};
use crate::opkind::OpKind;
use crate::model::{LoopData, Operation, ProjectData};

/// The name of a stored operation kind, translated ("pocket" → "Pocket"); a string that names no kind as it is written.
/// (`OpKind::label` names a kind.)
pub fn op_kind_label(kind: &str) -> String { OpKind::parse(kind).map_or_else(|| kind.to_string(), OpKind::label) }

/// What an operation is called: its own name, else its kind.
pub fn operation_name(op: &Operation) -> String {
    if op.name.trim().is_empty() { op.p.kind.label() } else { op.name.trim().to_string() }
}

/// What a placed Part instance is called: its own name, else its Part's name, numbered ("Side panel #2") when the Part has more than
/// one instance.
pub fn instance_label(d: &ProjectData, inst: &crate::model::PartInstance) -> String {
    if !inst.name.trim().is_empty() { return inst.name.trim().to_string(); }
    let part = d.parts.iter().find(|p| p.id == inst.part).map(|p| p.name.clone()).unwrap_or_default();
    let siblings: Vec<u64> = d.instances.iter().filter(|i| i.part == inst.part).map(|i| i.id).collect();
    if siblings.len() < 2 { return part; }
    let n = siblings.iter().position(|&id| id == inst.id).map_or(0, |k| k + 1);
    tr_f("{part} #{n}", &[("part", &part), ("n", &n)])
}

/// The operation with this id, by name.
pub fn operation_name_of(d: &ProjectData, id: i64) -> Option<String> { d.ops.iter().find(|o| o.id == id).map(operation_name) }

/// What kind of shape this is, untranslated (a key for `tr`).
pub fn shape_kind(l: &LoopData) -> &'static str {
    if l.pt.is_some() { n_("Point") }
    else if l.cr.is_some() { n_("Circle") }
    else if l.el.is_some() { n_("Ellipse") }
    else if l.rc.is_some() { n_("Rectangle") }
    else if l.c == 0 { if l.pts.len() <= 4 { n_("Line") } else { n_("Open path") } }
    else { n_("Shape") }
}

/// One row of the object list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The shapes the row stands for, by id (`LoopData::id`), in drawing order.
    pub shapes: Vec<u64>,
    /// The name shown: the user's, else the placed text's or import's name, else the kind and a number ("Circle 2").
    pub label: String,
    /// The user named it.
    pub named: bool,
    /// What it is, translated ("Circle", "Text", "Group of 4").
    pub kind: String,
    /// Every shape of the row is hidden / locked by its own flag.
    pub hidden: bool,
    pub locked: bool,
    /// Hidden or locked by its layer or a locked import, which the row's own buttons do not change.
    pub layer_hidden: bool,
    pub layer_locked: bool,
    /// The operations that use any of its shapes, by id, in the order of the operation list.
    pub ops: Vec<i64>,
    /// A Part's row (its id): `shapes` are its instances, and renaming it renames the Part.
    pub part: Option<u64>,
    /// An instance's row: `shapes` is the instance.
    pub instance: bool,
    /// Every instance of the row is not cut (`PartInstance::skip`).
    pub skipped: bool,
    /// Indented under its Part.
    pub depth: u8,
}

/// The name of the thing shape `id` belongs to, as the object list shows it.
pub fn shape_label(d: &ProjectData, id: u64) -> String {
    let unit = crate::selection::unit_of(d, &[id]);
    rows_for(d, &[unit]).pop().map(|r| r.label).unwrap_or_default()
}

/// The rows of the object list, one per unit, in drawing order.
pub fn rows(d: &ProjectData) -> Vec<Row> {
    let mut seen: std::collections::HashSet<u64> = Default::default();
    let mut units = Vec::new();
    for l in d.loops.iter() {
        if !seen.insert(l.id) { continue; }
        let in_text = l.grp.is_some_and(|g| d.groups.iter().any(|x| x.id == g && x.text.is_some()));
        let unit = if in_text || l.ug.is_some() {
            let u = crate::selection::unit_of(d, &[l.id]);
            seen.extend(u.iter().copied());
            u
        } else {
            vec![l.id]
        };
        units.push(unit);
    }
    let mut out = rows_for(d, &units);
    out.extend(part_rows(d));
    out
}

fn rows_for(d: &ProjectData, units: &[Vec<u64>]) -> Vec<Row> {
    // "Circle 1", "Circle 2", ... count the unnamed shapes of each kind over the whole drawing, so a number stays with its shape while
    // the list is filtered
    let mut counts: std::collections::HashMap<&'static str, usize> = Default::default();
    let mut numbered: std::collections::HashMap<u64, usize> = Default::default();
    for l in d.loops.iter() {
        if l.grp.is_some() || l.ug.is_some() { continue; }
        let n = counts.entry(shape_kind(l)).or_default();
        *n += 1;
        numbered.insert(l.id, *n);
    }
    let mut groups = 0usize;
    let mut group_no: std::collections::HashMap<i64, usize> = Default::default();
    for l in &d.loops { if let (None, Some(g)) = (l.grp, l.ug) { group_no.entry(g).or_insert_with(|| { groups += 1; groups }); } }
    let by_id: std::collections::HashMap<u64, &LoopData> = d.loops.iter().map(|l| (l.id, l)).collect();
    units.iter().filter(|u| !u.is_empty()).filter_map(|unit| {
        let loops: Vec<&LoopData> = unit.iter().filter_map(|id| by_id.get(id).copied()).collect();
        let first = *loops.first()?;
        let own = loops.iter().map(|l| l.name.trim()).find(|n| !n.is_empty()).map(str::to_string);
        let import = first.grp.and_then(|g| d.groups.iter().find(|x| x.id == g));
        let (kind, fallback) = if let Some(g) = import {
            let k = if g.text.is_some() { tr("Text").to_string() } else { tr_f("Import of {n}", &[("n", &loops.len())]) };
            (k, g.name.clone())
        } else if loops.len() > 1 || first.ug.is_some() {
            let k = tr_f("Group of {n}", &[("n", &loops.len())]);
            let n = first.ug.and_then(|g| group_no.get(&g)).copied().unwrap_or(1);
            (k, tr_f("Group {n}", &[("n", &n)]))
        } else {
            let k = tr_dyn(shape_kind(first));
            let n = numbered.get(&unit[0]).copied().unwrap_or(0).max(1);
            (k.clone(), format!("{k} {n}"))
        };
        let ops = d.ops.iter().map(|o| o.id).filter(|id| loops.iter().any(|l| l.uses_operation(*id))).collect();
        Some(Row {
            shapes: unit.clone(), named: own.is_some(), label: own.unwrap_or(fallback), kind,
            hidden: loops.iter().all(|l| l.hide), locked: loops.iter().all(|l| l.lock),
            layer_hidden: loops.iter().any(|l| !d.layers.is_empty() && d.layer_hidden(d.layer_of(l))),
            layer_locked: loops.iter().any(|l| (!d.layers.is_empty() && d.layer_locked(d.layer_of(l))) || l.grp.is_some_and(|g| d.groups.iter().any(|x| x.id == g && x.locked))),
            ops, part: None, instance: false, skipped: false, depth: 0,
        })
    }).collect()
}

/// The rows of the Parts: one per Part ("Side panel", "Part · 3 instances", which selects every instance), then one per instance
/// under it, in project order.
fn part_rows(d: &ProjectData) -> Vec<Row> {
    let mut out = Vec::new();
    for p in &d.parts {
        let insts: Vec<&crate::model::PartInstance> = d.instances.iter().filter(|i| i.part == p.id).collect();
        if insts.is_empty() { continue; }
        let ops: Vec<i64> = d.ops.iter().map(|o| o.id).filter(|id| p.loops.iter().any(|l| l.uses_operation(*id))).collect();
        out.push(Row {
            shapes: insts.iter().map(|i| i.id).collect(), label: p.name.clone(), named: true,
            kind: crate::i18n::tr_n(insts.len() as u64, "Part · {n} instance", "Part · {n} instances"),
            hidden: insts.iter().all(|i| i.hide), locked: insts.iter().all(|i| i.lock), layer_hidden: false, layer_locked: false,
            ops: ops.clone(), part: Some(p.id), instance: false, skipped: insts.iter().all(|i| i.skip), depth: 0,
        });
        for i in insts {
            out.push(Row {
                shapes: vec![i.id], label: instance_label(d, i), named: !i.name.trim().is_empty(), kind: tr("Instance").to_string(),
                hidden: i.hide, locked: i.lock, layer_hidden: false, layer_locked: false, ops: ops.clone(), part: None, instance: true,
                skipped: i.skip, depth: 1,
            });
        }
    }
    out
}

/// The row matches every word of `query` (in its name, its kind, the names of its operations or of its layer), ignoring case.
pub fn row_matches(d: &ProjectData, row: &Row, query: &str) -> bool {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() { return true; }
    let mut hay = format!("{} {}", row.label, row.kind);
    for id in &row.ops { if let Some(n) = operation_name_of(d, *id) { hay.push(' '); hay.push_str(&n); } }
    if let Some(l) = row.shapes.first().and_then(|&id| d.loops.iter().find(|x| x.id == id)) {
        let lay = d.layer_of(l);
        if let Some(x) = d.all_layers().into_iter().find(|x| x.id == lay) { hay.push(' '); hay.push_str(&x.name); }
    }
    let hay = hay.to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

/// Names the shapes of a row (the whole unit carries the name). An empty name takes it away. The text is kept as typed (a field being
/// typed in needs its spaces); the list shows it trimmed. True when something changed.
pub fn set_name(d: &mut ProjectData, shapes: &[u64], name: &str) -> bool {
    let name = if name.trim().is_empty() { "" } else { name };
    let first = shapes.first().copied();
    let set: std::collections::HashSet<u64> = shapes.iter().copied().collect();
    let mut changed = false;
    for l in &mut d.loops {
        if !set.contains(&l.id) { continue; }
        // the first shape holds the name; the others of the unit lose any older one, so the row shows one name
        let want = if Some(l.id) == first { name } else { "" };
        if l.name != want { l.name = want.to_string(); changed = true; }
    }
    for i in d.instances.iter_mut().filter(|i| set.contains(&i.id)) { if i.name != name { i.name = name.to_string(); changed = true; } }
    changed
}

/// Renames a Part (its row in the list); an empty name is refused, since a Part is always called something. True when it changed.
pub fn rename_part(d: &mut ProjectData, part: u64, name: &str) -> bool {
    if name.trim().is_empty() { return false; }
    match d.parts.iter_mut().find(|p| p.id == part) { Some(p) if p.name != name => { p.name = name.to_string(); true } _ => false }
}

/// Hides or shows, locks or unlocks the shapes of a row. True when something changed.
pub fn set_hidden(d: &mut ProjectData, shapes: &[u64], hidden: bool) -> bool {
    let set: std::collections::HashSet<u64> = shapes.iter().copied().collect();
    let mut changed = false;
    for l in &mut d.loops { if set.contains(&l.id) { changed |= l.hide != hidden; l.hide = hidden; } }
    for i in &mut d.instances { if set.contains(&i.id) { changed |= i.hide != hidden; i.hide = hidden; } }
    changed
}
pub fn set_locked(d: &mut ProjectData, shapes: &[u64], locked: bool) -> bool {
    let set: std::collections::HashSet<u64> = shapes.iter().copied().collect();
    let mut changed = false;
    for l in &mut d.loops { if set.contains(&l.id) { changed |= l.lock != locked; l.lock = locked; } }
    for i in &mut d.instances { if set.contains(&i.id) { changed |= i.lock != locked; i.lock = locked; } }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    #[test]
    fn parts_are_listed_with_their_instances_under_them() {
        let mut d = project();
        let sel = [d.loops[1].id, d.loops[2].id].into_iter().collect();
        let a = crate::parts::make_part(&mut d, &sel, "Holes").unwrap();
        let b = crate::parts::duplicate_instance(&mut d, a, 0.0, 30.0).unwrap();
        let r = rows(&d);
        let labels: Vec<&str> = r.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Rectangle 1", "Point 1", "Holes", "Holes #1", "Holes #2"]);
        assert_eq!((r[2].part, r[2].kind.as_str(), r[2].shapes.clone()), (d.parts.first().map(|p| p.id), "Part · 2 instances", vec![a, b]));
        assert!(r[3].instance && r[3].depth == 1 && !r[3].skipped);
        assert!(set_hidden(&mut d, &[b], true) && set_locked(&mut d, &[b], true));
        assert!(crate::parts::set_skip(&mut d, &[b].into_iter().collect(), true));
        let r = rows(&d);
        assert!(r[4].hidden && r[4].locked && r[4].skipped && !r[2].skipped, "the Part row is skipped only when all are");
        assert!(set_name(&mut d, &[b], "Spare"));
        assert_eq!(rows(&d)[4].label, "Spare");
        let part = d.parts[0].id;
        assert!(rename_part(&mut d, part, "Bracket") && !rename_part(&mut d, part, " "));
        assert_eq!(rows(&d)[3].label, "Bracket #1");
    }

    fn project() -> ProjectData {
        let mut d = shapes::blank_project().data;
        d.loops = vec![
            shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0),
            shapes::new_circle([10.0, 10.0], 2.0, 0),
            shapes::new_circle([90.0, 10.0], 2.0, 0),
            shapes::new_point([50.0, 30.0], 0),
        ];
        crate::ids::normalize(&mut d);
        d
    }

    #[test]
    fn unnamed_shapes_are_called_by_kind_and_number_and_names_replace_that() {
        let mut d = project();
        let r = rows(&d);
        assert_eq!(r.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), ["Rectangle 1", "Circle 1", "Circle 2", "Point 1"]);
        assert!(r.iter().all(|r| !r.named));
        let first = vec![d.loops[0].id];
        assert!(set_name(&mut d, &first, "Outer edge "));
        assert!(!set_name(&mut d, &first, "Outer edge "), "the same name again changes nothing");
        let r = rows(&d);
        assert_eq!(r[0].label, "Outer edge");
        assert!(r[0].named);
        assert_eq!(r[0].kind, "Rectangle");
        assert_eq!(r[2].label, "Circle 2", "the other numbers stay");
        assert_eq!(shape_label(&d, first[0]), "Outer edge");
        assert!(set_name(&mut d, &first, "  "));
        assert_eq!(rows(&d)[0].label, "Rectangle 1");
    }

    #[test]
    fn a_group_is_one_row_and_its_name_sits_on_its_first_shape() {
        let mut d = project();
        let pair = vec![d.loops[1].id, d.loops[2].id];
        crate::selection::group(&mut d, &pair.iter().copied().collect()).unwrap();
        let r = rows(&d);
        assert_eq!(r.len(), 3);
        assert_eq!(r[1].shapes, pair);
        assert_eq!(r[1].label, "Group 1");
        assert_eq!(r[1].kind, "Group of 2");
        d.loops[2].name = "stale".into();
        set_name(&mut d, &r[1].shapes, "Mounting holes");
        assert_eq!(d.loops[1].name, "Mounting holes");
        assert!(d.loops[2].name.is_empty());
        assert_eq!(rows(&d)[1].label, "Mounting holes");
    }

    #[test]
    fn search_finds_names_kinds_operations_and_layers() {
        let mut d = project();
        let first = vec![d.loops[0].id];
        set_name(&mut d, &first, "Outer edge");
        crate::shapes::add_operation(&mut d, &[first[0]].into_iter().collect(), OpKind::Outside);
        let id = d.act;
        let lay = d.add_layer("Hardware");
        d.loops[1].lay = Some(lay);
        let r = rows(&d);
        let hits = |q: &str| r.iter().filter(|x| row_matches(&d, x, q)).map(|x| x.label.clone()).collect::<Vec<_>>();
        assert_eq!(hits("outer"), ["Outer edge"]);
        assert_eq!(hits("EDGE rect"), ["Outer edge"], "every word, any case, in the name or kind");
        assert_eq!(hits("profile"), ["Outer edge"], "the operation's name");
        assert_eq!(hits("hardware"), ["Circle 1"], "the layer's name");
        assert_eq!(hits("circle").len(), 2);
        assert_eq!(hits("").len(), 4);
        assert!(hits("drill").is_empty());
        assert_eq!(r[0].ops, vec![id]);
    }

    #[test]
    fn hiding_and_locking_a_row_reach_the_canvas_rules() {
        let mut d = project();
        let (h, l) = (vec![d.loops[1].id], vec![d.loops[2].id]);
        assert!(set_hidden(&mut d, &h, true));
        assert!(set_locked(&mut d, &l, true));
        assert!(d.shape_hidden(&d.loops[1]) && !d.shape_hidden(&d.loops[2]));
        assert!(d.shape_locked(&d.loops[2]) && !d.shape_locked(&d.loops[1]));
        let r = rows(&d);
        assert!(r[1].hidden && !r[1].locked && r[2].locked);
        // the flags are saved only when set, so old files are written as they were
        let json = serde_json::to_string(&d.loops[0]).unwrap();
        assert!(!json.contains("hide") && !json.contains("lock") && !json.contains("name"), "{json}");
        let back: LoopData = serde_json::from_str(&serde_json::to_string(&d.loops[1]).unwrap()).unwrap();
        assert!(back.hide);
    }
}
