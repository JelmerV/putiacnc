//! The names of things as the user sees them, and the object list of the left panel.
//!
//! A shape can carry a name the user gave it ("Outer edge", "Mounting holes", "Lettering"). The object list shows one row per thing a
//! click picks as one (a shape, a placed text, a user group; `selection::unit_of`), with its name, what it is and the operations that cut
//! it, and filters the rows by words typed in its search box. Hiding and locking a row sets the flags on every shape of it.
use crate::i18n::{n_, tr, tr_dyn, tr_f};
use crate::model::{Layer, LoopData, Operation, ProjectData};
use crate::opkind::OpKind;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Synthetic layer id used to track collapse state for the Mixed-layers bucket (legacy/hand-edited cross-layer groups).
pub const MIXED_LAYER_ID: i64 = i64::MIN;
/// Synthetic section id used to track collapse state for the Linked Parts section.
pub const PARTS_SECTION_ID: i64 = i64::MIN + 1;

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

/// Geometry/unit kind for icon display, independent of translations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Point,
    Circle,
    Ellipse,
    Rect,
    Line,
    OpenPath,
    Shape,
    Text,
    Group,
    Part,
    PartInstance,
}

/// Which layer(s) a row's shapes belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerRef {
    /// Every shape of the row is on this layer id.
    Single(i64),
    /// A legacy/hand-edited group whose shapes span multiple layers (sorted unique layer ids).
    Mixed(Vec<i64>),
}

impl LayerRef {
    /// The single layer id when all shapes share one layer.
    pub fn single(&self) -> Option<i64> {
        match self {
            LayerRef::Single(id) => Some(*id),
            LayerRef::Mixed(_) => None,
        }
    }
}

/// What kind of shape this is, untranslated (a key for `tr`).
pub fn shape_kind(l: &LoopData) -> &'static str {
    match shape_row_kind(l) {
        RowKind::Point => n_("Point"),
        RowKind::Circle => n_("Circle"),
        RowKind::Ellipse => n_("Ellipse"),
        RowKind::Rect => n_("Rectangle"),
        RowKind::Line => n_("Line"),
        RowKind::OpenPath => n_("Open path"),
        _ => n_("Shape"),
    }
}

/// Typed geometry kind of a single shape.
pub fn shape_row_kind(l: &LoopData) -> RowKind {
    if l.pt.is_some() { RowKind::Point }
    else if l.cr.is_some() { RowKind::Circle }
    else if l.el.is_some() { RowKind::Ellipse }
    else if l.rc.is_some() { RowKind::Rect }
    else if l.c == 0 { if l.pts.len() <= 4 { RowKind::Line } else { RowKind::OpenPath } }
    else { RowKind::Shape }
}

/// One row of the object list.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The shapes the row stands for, by id (`LoopData::id`), in drawing order.
    pub shapes: Vec<u64>,
    /// The name shown: the user's, else the placed text's name, else the kind and a number ("Circle 2").
    pub label: String,
    /// The user named it.
    pub named: bool,
    /// What it is, translated ("Circle", "Text", "Group of 4").
    pub kind: String,
    /// Typed geometry/unit kind for picking a row icon.
    pub row_kind: RowKind,
    /// Layer membership of the row's shapes (never silently collapsed to the first shape if mixed).
    pub layer: LayerRef,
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

/// One visible entry in the flattened Objects tree, ready for virtualized rendering (`ScrollArea::show_rows`).
#[derive(Debug, Clone, PartialEq)]
pub enum TreeItem {
    /// A drawing layer container header.
    Layer {
        layer: Layer,
        /// Total object units on this layer (before search filtering).
        total_count: usize,
        /// Matching object units under this layer (equals `total_count` when query is empty).
        shown_count: usize,
        /// Operations that cut this whole layer (`OpParams::layers`).
        layer_ops: Vec<i64>,
        /// Whether this layer's children are currently shown.
        expanded: bool,
        /// Whether new shapes are drawn on this layer (`ProjectData::active_layer`).
        active: bool,
    },
    /// Synthetic bucket shown only when legacy/hand-edited groups span multiple layers.
    MixedHeader {
        count: usize,
        expanded: bool,
    },
    /// Collapsible section header for Linked Parts and their instances (shown when `ProjectData::parts` is non-empty).
    PartsHeader {
        count: usize,
        expanded: bool,
    },
    /// An object, Part, or Part instance row nested under its header, indexing into [`Tree::rows`].
    Object {
        row_index: usize,
    },
}

/// Flattened hierarchical Objects view built from `ProjectData`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tree {
    /// Every object row in the project, in drawing order.
    pub rows: Vec<Row>,
    /// Visible flattened items (layer headers and expanded object rows), in display order.
    pub items: Vec<TreeItem>,
    /// Indices into `rows` of all objects matching the current search query.
    pub matched_rows: Vec<usize>,
    /// Number of object rows hidden by their own eye flag (`Row::hidden`).
    pub hidden_objects: usize,
    /// Whether any layer is hidden.
    pub any_layer_hidden: bool,
}

/// The name of the thing shape `id` belongs to, as the object list shows it.
pub fn shape_label(d: &ProjectData, id: u64) -> String {
    let unit = crate::selection::unit_of(d, &[id]);
    rows_for(d, &[unit]).pop().map(|r| r.label).unwrap_or_default()
}

/// The rows of the object list, one per unit, in drawing order.
pub fn rows(d: &ProjectData) -> Vec<Row> {
    let text_groups: HashSet<i64> = d.groups.iter().filter(|g| g.text.is_some()).map(|g| g.id).collect();
    let mut seen: HashSet<u64> = HashSet::with_capacity(d.loops.len());
    let mut units = Vec::new();
    for l in d.loops.iter() {
        if !seen.insert(l.id) { continue; }
        let in_text = l.grp.is_some_and(|g| text_groups.contains(&g));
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
    let text_groups: HashSet<i64> = d.groups.iter().filter(|g| g.text.is_some()).map(|g| g.id).collect();
    let locked_groups: HashSet<i64> = d.groups.iter().filter(|g| g.locked).map(|g| g.id).collect();
    let hidden_layers: HashSet<i64> = d.layers.iter().filter(|l| l.hidden).map(|l| l.id).collect();
    let locked_layers: HashSet<i64> = d.layers.iter().filter(|l| l.locked).map(|l| l.id).collect();
    let valid_layers: HashSet<i64> = d.layers.iter().map(|l| l.id).collect();
    let layer_of = |l: &LoopData| -> i64 {
        let id = l.lay.unwrap_or(0);
        if id == 0 || valid_layers.contains(&id) { id } else { 0 }
    };

    // "Circle 1", "Circle 2", ... count the standalone shapes of each kind over the whole drawing
    // (including individual shapes from an SVG/DXF import), so a number stays with its shape while filtered.
    let mut counts: HashMap<&'static str, usize> = Default::default();
    let mut numbered: HashMap<u64, usize> = Default::default();
    for l in d.loops.iter() {
        let in_text = l.grp.is_some_and(|g| text_groups.contains(&g));
        if in_text || l.ug.is_some() { continue; }
        let n = counts.entry(shape_kind(l)).or_default();
        *n += 1;
        numbered.insert(l.id, *n);
    }
    let mut groups = 0usize;
    let mut group_no: HashMap<i64, usize> = Default::default();
    for l in &d.loops {
        let in_text = l.grp.is_some_and(|g| text_groups.contains(&g));
        if let (false, Some(g)) = (in_text, l.ug) {
            group_no.entry(g).or_insert_with(|| { groups += 1; groups });
        }
    }
    let by_id: HashMap<u64, &LoopData> = d.loops.iter().map(|l| (l.id, l)).collect();
    units.iter().filter(|u| !u.is_empty()).filter_map(|unit| {
        let loops: Vec<&LoopData> = unit.iter().filter_map(|id| by_id.get(id).copied()).collect();
        let first = *loops.first()?;
        let own = loops.iter().map(|l| l.name.trim()).find(|n| !n.is_empty()).map(str::to_string);
        let text_group = first.grp
            .and_then(|g| d.groups.iter().find(|x| x.id == g && x.text.is_some()))
            .filter(|g| loops.iter().all(|l| l.grp == Some(g.id)));
        let (row_kind, kind, fallback) = if let Some(g) = text_group {
            (RowKind::Text, tr("Text").to_string(), g.name.clone())
        } else if loops.len() > 1 || first.ug.is_some() {
            let k = tr_f("Group of {n}", &[("n", &loops.len())]);
            let n = first.ug.and_then(|g| group_no.get(&g)).copied().unwrap_or(1);
            (RowKind::Group, k, tr_f("Group {n}", &[("n", &n)]))
        } else {
            let rk = shape_row_kind(first);
            let k = tr_dyn(shape_kind(first));
            let n = numbered.get(&unit[0]).copied().unwrap_or(0).max(1);
            (rk, k.clone(), format!("{k} {n}"))
        };
        let mut lay_ids: Vec<i64> = loops.iter().map(|l| layer_of(l)).collect();
        lay_ids.sort_unstable();
        lay_ids.dedup();
        let layer = match lay_ids.as_slice() {
            [only] => LayerRef::Single(*only),
            _ => LayerRef::Mixed(lay_ids),
        };
        let ops = d.ops.iter().filter(|o| loops.iter().any(|l| d.op_cuts(o, l))).map(|o| o.id).collect();
        Some(Row {
            shapes: unit.clone(),
            named: own.is_some(),
            label: own.unwrap_or(fallback),
            kind,
            row_kind,
            layer,
            hidden: loops.iter().all(|l| l.hide),
            locked: loops.iter().all(|l| l.lock),
            layer_hidden: !hidden_layers.is_empty() && loops.iter().any(|l| hidden_layers.contains(&layer_of(l))),
            layer_locked: (!locked_layers.is_empty() && loops.iter().any(|l| locked_layers.contains(&layer_of(l))))
                || (!locked_groups.is_empty() && loops.iter().any(|l| l.grp.is_some_and(|g| locked_groups.contains(&g)))),
            ops,
            part: None,
            instance: false,
            skipped: false,
            depth: 0,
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
        let ops: Vec<i64> = d.ops.iter().filter(|o| p.loops.iter().any(|l| d.op_cuts(o, l))).map(|o| o.id).collect();
        out.push(Row {
            shapes: insts.iter().map(|i| i.id).collect(),
            label: p.name.clone(),
            named: true,
            kind: crate::i18n::tr_n(insts.len() as u64, "Part · {n} instance", "Part · {n} instances"),
            row_kind: RowKind::Part,
            layer: LayerRef::Single(0),
            hidden: insts.iter().all(|i| i.hide),
            locked: insts.iter().all(|i| i.lock),
            layer_hidden: false,
            layer_locked: false,
            ops: ops.clone(),
            part: Some(p.id),
            instance: false,
            skipped: insts.iter().all(|i| i.skip),
            depth: 0,
        });
        for i in insts {
            out.push(Row {
                shapes: vec![i.id],
                label: instance_label(d, i),
                named: !i.name.trim().is_empty(),
                kind: tr("Instance").to_string(),
                row_kind: RowKind::PartInstance,
                layer: LayerRef::Single(0),
                hidden: i.hide,
                locked: i.lock,
                layer_hidden: false,
                layer_locked: false,
                ops: ops.clone(),
                part: None,
                instance: true,
                skipped: i.skip,
                depth: 1,
            });
        }
    }
    out
}

fn words_match(hay: &str, words: &[String]) -> bool {
    let lower = hay.to_lowercase();
    words.iter().all(|w| lower.contains(w.as_str()))
}

fn row_matches_with(
    row: &Row,
    words: &[String],
    op_names: &HashMap<i64, String>,
    layer_names: &HashMap<i64, String>,
    loop_import_names: &HashMap<u64, String>,
) -> bool {
    if words.is_empty() { return true; }
    let mut hay = format!("{} {}", row.label, row.kind);
    for id in &row.ops {
        if let Some(n) = op_names.get(id) { hay.push(' '); hay.push_str(n); }
    }
    if row.part.is_none() && !row.instance {
        match &row.layer {
            LayerRef::Single(id) => {
                if let Some(n) = layer_names.get(id) { hay.push(' '); hay.push_str(n); }
            }
            LayerRef::Mixed(ids) => {
                for id in ids {
                    if let Some(n) = layer_names.get(id) { hay.push(' '); hay.push_str(n); }
                }
            }
        }
        if let Some(first) = row.shapes.first() {
            if let Some(n) = loop_import_names.get(first) { hay.push(' '); hay.push_str(n); }
        }
    }
    words_match(&hay, words)
}

/// The row matches every word of `query` (in its name, its kind, its operations, its layer(s), or its import file), ignoring case.
pub fn row_matches(d: &ProjectData, row: &Row, query: &str) -> bool {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() { return true; }
    let op_names: HashMap<i64, String> = d.ops.iter().map(|o| (o.id, operation_name(o))).collect();
    let layer_names: HashMap<i64, String> = d.all_layers().into_iter().map(|l| (l.id, l.name)).collect();
    let import_names: HashMap<i64, &str> = d.groups.iter().filter(|g| g.text.is_none()).map(|g| (g.id, g.name.as_str())).collect();
    let mut loop_import_names = HashMap::new();
    if let Some(&first) = row.shapes.first() {
        if let Some(name) = d.loops.iter().find(|l| l.id == first).and_then(|l| l.grp).and_then(|g| import_names.get(&g)) {
            loop_import_names.insert(first, (*name).to_string());
        }
    }
    row_matches_with(row, &words, &op_names, &layer_names, &loop_import_names)
}

/// Builds the flattened Objects hierarchy for `d`, filtered by `query` and respecting `collapsed_layers`.
/// When `query` is non-empty, layers and sections with matching items auto-expand and empty non-matching ones are omitted.
pub fn tree(d: &ProjectData, query: &str, collapsed_layers: &HashSet<i64>) -> Tree {
    let rows = rows(d);
    let all_layers = d.all_layers();
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let searching = !words.is_empty();

    let op_names: HashMap<i64, String> = d.ops.iter().map(|o| (o.id, operation_name(o))).collect();
    let layer_names: HashMap<i64, String> = all_layers.iter().map(|l| (l.id, l.name.clone())).collect();
    let import_names: HashMap<i64, &str> = d.groups.iter().filter(|g| g.text.is_none()).map(|g| (g.id, g.name.as_str())).collect();
    let loop_import_names: HashMap<u64, String> = if import_names.is_empty() {
        HashMap::new()
    } else {
        d.loops.iter().filter_map(|l| l.grp.and_then(|g| import_names.get(&g)).map(|n| (l.id, (*n).to_string()))).collect()
    };

    let mut by_layer: HashMap<i64, Vec<usize>> = HashMap::with_capacity(all_layers.len());
    let mut mixed: Vec<usize> = Vec::new();
    let mut part_indices: Vec<usize> = Vec::new();
    let mut hidden_objects = 0usize;
    for (idx, row) in rows.iter().enumerate() {
        if row.hidden && row.part.is_none() { hidden_objects += 1; }
        if row.part.is_some() || row.instance {
            part_indices.push(idx);
            continue;
        }
        match &row.layer {
            LayerRef::Single(id) => by_layer.entry(*id).or_default().push(idx),
            LayerRef::Mixed(_) => mixed.push(idx),
        }
    }

    let active_layer = if d.active_layer == 0 || all_layers.iter().any(|l| l.id == d.active_layer) {
        d.active_layer
    } else {
        0
    };

    let mut items = Vec::with_capacity(all_layers.len() + rows.len() + 2);
    let mut matched_rows = Vec::new();

    for layer in all_layers {
        let all_on_layer = by_layer.remove(&layer.id).unwrap_or_default();
        let total_count = all_on_layer.len();
        let layer_ops: Vec<i64> = d.ops_cutting_layer(layer.id).into_iter().map(|o| o.id).collect();
        let shown: Vec<usize> = if searching {
            all_on_layer.into_iter().filter(|&idx| row_matches_with(&rows[idx], &words, &op_names, &layer_names, &loop_import_names)).collect()
        } else {
            all_on_layer
        };
        if searching && shown.is_empty() && !words_match(&layer.name, &words) {
            continue;
        }
        let expanded = if searching { !shown.is_empty() } else { !collapsed_layers.contains(&layer.id) };
        let shown_count = shown.len();
        let active = active_layer == layer.id;
        items.push(TreeItem::Layer { layer, total_count, shown_count, layer_ops, expanded, active });
        matched_rows.extend(shown.iter().copied());
        if expanded {
            for row_index in shown {
                items.push(TreeItem::Object { row_index });
            }
        }
    }

    if !mixed.is_empty() {
        let shown_mixed: Vec<usize> = if searching {
            mixed.into_iter().filter(|&idx| row_matches_with(&rows[idx], &words, &op_names, &layer_names, &loop_import_names)).collect()
        } else {
            mixed
        };
        if !shown_mixed.is_empty() {
            let expanded = if searching { true } else { !collapsed_layers.contains(&MIXED_LAYER_ID) };
            items.push(TreeItem::MixedHeader { count: shown_mixed.len(), expanded });
            matched_rows.extend(shown_mixed.iter().copied());
            if expanded {
                for row_index in shown_mixed {
                    items.push(TreeItem::Object { row_index });
                }
            }
        }
    }

    if !part_indices.is_empty() {
        let shown_parts: Vec<usize> = if searching {
            part_indices.into_iter().filter(|&idx| row_matches_with(&rows[idx], &words, &op_names, &layer_names, &loop_import_names)).collect()
        } else {
            part_indices
        };
        if !shown_parts.is_empty() {
            let expanded = if searching { true } else { !collapsed_layers.contains(&PARTS_SECTION_ID) };
            let part_count = shown_parts.iter().filter(|&&idx| rows[idx].part.is_some()).count().max(shown_parts.len());
            items.push(TreeItem::PartsHeader { count: part_count, expanded });
            matched_rows.extend(shown_parts.iter().copied());
            if expanded {
                for row_index in shown_parts {
                    items.push(TreeItem::Object { row_index });
                }
            }
        }
    }

    let any_layer_hidden = d.layers.iter().any(|l| l.hidden);
    Tree { rows, items, matched_rows, hidden_objects, any_layer_hidden }
}

/// Number of object units on layer `layer_id` (matching the unified Objects tree).
pub fn layer_object_count(d: &ProjectData, layer_id: i64) -> usize {
    rows(d).into_iter().filter(|r| r.part.is_none() && !r.instance && r.layer == LayerRef::Single(layer_id)).count()
}

/// Moves `shapes` (expanded to whole selection units so groups and placed texts stay intact) onto `layer_id`.
/// Returns `true` when any shape changed layer.
pub fn move_to_layer(d: &mut ProjectData, shapes: &[u64], layer_id: i64) -> bool {
    if shapes.is_empty() { return false; }
    let target = if layer_id == 0 || d.layers.iter().any(|l| l.id == layer_id) { layer_id } else { 0 };
    let lay = (target != 0).then_some(target);
    let unit: HashSet<u64> = crate::selection::unit_of(d, shapes).into_iter().collect();
    let mut changed = false;
    for l in &mut d.loops {
        if unit.contains(&l.id) && l.lay != lay {
            l.lay = lay;
            changed = true;
        }
    }
    changed
}

/// Selects all visible objects on `layer_id`, expanding to whole selection units and skipping hidden units.
pub fn select_layer(d: &ProjectData, layer_id: i64) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    for row in rows(d) {
        if row.part.is_some() || row.instance || row.hidden || row.layer_hidden { continue; }
        let on_layer = match &row.layer {
            LayerRef::Single(id) => *id == layer_id,
            LayerRef::Mixed(ids) => ids.contains(&layer_id),
        };
        if on_layer { out.extend(row.shapes); }
    }
    out
}

/// Deletes layer `layer_id` (refusing Layer 0), moving its shapes to Layer 0, cleaning layer-based operations,
/// and updating `active_layer` if needed. Returns `true` when the layer was removed.
pub fn delete_layer(d: &mut ProjectData, layer_id: i64) -> bool {
    d.remove_layer(layer_id)
}

/// Names the shapes of a row (the whole unit carries the name). An empty name takes it away. The text is kept as typed (a field being
/// typed in needs its spaces); the list shows it trimmed. True when something changed.
pub fn set_name(d: &mut ProjectData, shapes: &[u64], name: &str) -> bool {
    let name = if name.trim().is_empty() { "" } else { name };
    let first = shapes.first().copied();
    let set: HashSet<u64> = shapes.iter().copied().collect();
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
    let set: HashSet<u64> = shapes.iter().copied().collect();
    let mut changed = false;
    for l in &mut d.loops { if set.contains(&l.id) { changed |= l.hide != hidden; l.hide = hidden; } }
    for i in &mut d.instances { if set.contains(&i.id) { changed |= i.hide != hidden; i.hide = hidden; } }
    changed
}
pub fn set_locked(d: &mut ProjectData, shapes: &[u64], locked: bool) -> bool {
    let set: HashSet<u64> = shapes.iter().copied().collect();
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
        assert_eq!(r.iter().map(|r| r.row_kind).collect::<Vec<_>>(), [RowKind::Rect, RowKind::Circle, RowKind::Circle, RowKind::Point]);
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
        assert_eq!(r[1].row_kind, RowKind::Group);
        d.loops[2].name = "stale".into();
        set_name(&mut d, &r[1].shapes, "Mounting holes");
        assert_eq!(d.loops[1].name, "Mounting holes");
        assert!(d.loops[2].name.is_empty());
        assert_eq!(rows(&d)[1].label, "Mounting holes");
    }

    #[test]
    fn imported_svg_shapes_keep_geometry_kind_and_remain_searchable_by_filename() {
        let mut d = project();
        d.groups.push(crate::model::ShapeGroup { id: 9, name: "bracket.svg".into(), locked: false, text: None });
        d.loops[1].grp = Some(9);
        d.loops[2].grp = Some(9);
        let r = rows(&d);
        assert_eq!(r[1].label, "Circle 1");
        assert_eq!(r[1].row_kind, RowKind::Circle);
        assert_eq!(r[2].label, "Circle 2");
        assert!(row_matches(&d, &r[1], "bracket"));
        assert!(!row_matches(&d, &r[0], "bracket"));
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

    #[test]
    fn tree_groups_objects_by_layer_respects_collapse_and_auto_expands_on_search() {
        let mut d = project();
        let cut = d.add_layer("Cut");
        d.active_layer = cut;
        d.loops[1].lay = Some(cut);
        d.loops[2].lay = Some(cut);

        let collapsed: HashSet<i64> = [0].into_iter().collect();
        let t = tree(&d, "", &collapsed);
        // Layer 1 (collapsed, 2 shapes), Cut (expanded, active, 2 shapes + 2 object items)
        assert_eq!(t.items.len(), 4);
        assert!(matches!(&t.items[0], TreeItem::Layer { layer, total_count: 2, shown_count: 2, expanded: false, active: false, .. } if layer.id == 0));
        assert!(matches!(&t.items[1], TreeItem::Layer { layer, total_count: 2, shown_count: 2, expanded: true, active: true, .. } if layer.id == cut));
        assert!(matches!(t.items[2], TreeItem::Object { row_index: 1 }));
        assert!(matches!(t.items[3], TreeItem::Object { row_index: 2 }));

        // Searching "rect" hides Cut (0 matches) and auto-expands collapsed Layer 1
        let s = tree(&d, "rect", &collapsed);
        assert_eq!(s.items.len(), 2);
        assert!(matches!(&s.items[0], TreeItem::Layer { layer, total_count: 2, shown_count: 1, expanded: true, .. } if layer.id == 0));
        assert!(matches!(s.items[1], TreeItem::Object { row_index: 0 }));
        assert_eq!(s.matched_rows, vec![0]);

        // Searching an empty layer by its own name still shows its header
        let empty = d.add_layer("Guides");
        let g = tree(&d, "guides", &collapsed);
        assert_eq!(g.items.len(), 1);
        assert!(matches!(&g.items[0], TreeItem::Layer { layer, total_count: 0, shown_count: 0, .. } if layer.id == empty));
    }

    #[test]
    fn mixed_layer_legacy_groups_are_not_silently_assigned_and_move_whole_unit() {
        let mut d = project();
        let lay = d.add_layer("Two");
        // Hand-crafted legacy cross-layer group
        d.loops[1].ug = Some(77);
        d.loops[2].ug = Some(77);
        d.loops[2].lay = Some(lay);

        let r = rows(&d);
        assert_eq!(r[1].layer, LayerRef::Mixed(vec![0, lay]));
        assert!(row_matches(&d, &r[1], "Two"), "search finds every layer of a mixed group");
        assert!(row_matches(&d, &r[1], "Layer 1"));

        let t = tree(&d, "", &HashSet::new());
        assert!(t.items.iter().any(|i| matches!(i, TreeItem::MixedHeader { count: 1, expanded: true })));

        // Moving any member moves the whole group onto one layer, removing the mixed bucket
        let id1 = d.loops[1].id;
        assert!(move_to_layer(&mut d, &[id1], lay));
        assert_eq!(d.loops[1].lay, Some(lay));
        assert_eq!(d.loops[2].lay, Some(lay));
        let t2 = tree(&d, "", &HashSet::new());
        assert!(!t2.items.iter().any(|i| matches!(i, TreeItem::MixedHeader { .. })));
        assert_eq!(layer_object_count(&d, lay), 1);
    }

    #[test]
    fn select_layer_and_delete_layer_preserve_units_and_skip_hidden() {
        let mut d = project();
        let lay = d.add_layer("Parts");
        let pair = vec![d.loops[1].id, d.loops[2].id];
        crate::selection::group(&mut d, &pair.iter().copied().collect()).unwrap();
        let id1 = d.loops[1].id;
        assert!(move_to_layer(&mut d, &[id1], lay));
        d.loops[3].lay = Some(lay);
        d.loops[3].hide = true;

        let sel = select_layer(&d, lay);
        assert_eq!(sel, pair.into_iter().collect(), "selects visible group unit and skips hidden shape");

        assert!(!delete_layer(&mut d, 0), "Layer 0 cannot be deleted");
        d.active_layer = lay;
        assert!(delete_layer(&mut d, lay));
        assert_eq!(d.active_layer, 0);
        assert!(d.loops.iter().all(|l| l.lay.is_none()));
    }
}
