//! Linked Parts: a reusable design (`PartDef`, in local coordinates) placed as instances (`PartInstance`). The instances are cut
//! as copies of the Part's shapes (`expand::for_cutting`), so a change to the Part reaches every instance, and a duplicated,
//! arrayed or mirrored instance carries its operations, tabs and start points along.
//!
//! The placement rules (one encoding per placement, winding, start points, shape metadata) live here, and so do the edits that
//! make, copy, mirror, detach and break Parts. Every edit is a pure function of the project, run through `Document::edit`.
use crate::i18n::tr_f;
use crate::ids::OperationId;
use crate::model::{LoopData, PartDef, PartInstance, PartTabPt, ProjectData, TabPt};
use crate::opkind::OpKind;
use crate::shapes::{self, S};
use std::collections::{BTreeSet, HashMap, HashSet};

fn to_i(v: f64) -> i64 {
    (v * S).round() as i64
}

/// A rotation brought into `[0°, 360°)`.
pub fn canonical_rot(deg: f64) -> f64 {
    if !deg.is_finite() {
        return 0.0;
    }
    let r = deg.rem_euclid(360.0);
    if r >= 360.0 - 1e-9 || r.abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

/// Where the local point `p` (mm) of an instance's Part lands on the stock: mirrored left to right first (when `mirror`), then
/// turned counter-clockwise by `rot_deg` about the local origin, then moved to `(x, y)`.
pub fn to_world(inst: &PartInstance, p: [f64; 2]) -> [f64; 2] {
    let x = if inst.mirror { -p[0] } else { p[0] };
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    [inst.x + x * c - p[1] * s, inst.y + x * s + p[1] * c]
}

/// The inverse of [`to_world`]: the local point of the instance's Part that lands on world point `w`.
pub fn to_local(inst: &PartInstance, w: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = (w[0] - inst.x, w[1] - inst.y);
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    let x = dx * c + dy * s;
    let y = -dx * s + dy * c;
    [if inst.mirror { -x } else { x }, y]
}

/// The rotation is a whole number of quarter turns (within 1e-6°): rectangles and ellipses stay what they are.
fn quarter_turn(deg: f64) -> bool {
    let q = deg / 90.0;
    ((q - q.round()) * 90.0).abs() < 1e-6
}

/// Mirrors an instance's placement on the stock: left to right about the vertical line `x = c`, or top to bottom about the
/// horizontal line `y = c`. The flip toggles `mirror` and the rotation becomes `−rot` (left to right) or `180° − rot` (top to
/// bottom), so the placement keeps one encoding; the origin is mirrored about the line.
pub fn mirror_placement(inst: &mut PartInstance, left_right: bool, c: f64) {
    inst.mirror = !inst.mirror;
    if left_right {
        inst.rot_deg = canonical_rot(-inst.rot_deg);
        inst.x = 2.0 * c - inst.x;
    } else {
        inst.rot_deg = canonical_rot(180.0 - inst.rot_deg);
        inst.y = 2.0 * c - inst.y;
    }
}

#[inline]
fn reverse_pairs_in_place(pts: &mut Vec<i64>) {
    let n = pts.len() / 2;
    pts.truncate(n * 2);
    pts.as_chunks_mut::<2>().0.reverse();
}

/// A shape of a Part as the instance places it on the stock. A mirrored instance reverses the point order of every closed shape
/// (as `shapes::mirror_x` does), so climb and conventional milling stay physically right; open paths keep their order. The start
/// point is measured again on the placed shape. Circles and drill points stay what they are; rectangles and ellipses only under a
/// whole number of quarter turns. The id, groups and live array are the caller's to set.
pub fn shape_world(inst: &PartInstance, l: &LoopData) -> LoopData {
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    let to_w = |p: [f64; 2]| {
        let x = if inst.mirror { -p[0] } else { p[0] };
        [inst.x + x * c - p[1] * s, inst.y + x * s + p[1] * c]
    };
    let start = l
        .start
        .and_then(|f| shapes::point_at_fraction(l, f))
        .map(to_w);
    let mut o = l.clone();
    for pt in o.pts.chunks_exact_mut(2) {
        let w = to_w([pt[0] as f64 / S, pt[1] as f64 / S]);
        pt[0] = to_i(w[0]);
        pt[1] = to_i(w[1]);
    }
    if inst.mirror && o.closed() && o.pts.len() / 2 > 2 {
        reverse_pairs_in_place(&mut o.pts);
    }
    if let Some(p) = start {
        o.start = shapes::fraction_at(&o, p).map(|(f, _)| f).or(o.start);
    }
    if !quarter_turn(inst.rot_deg) {
        o.rc = None;
        o.el = None;
    }
    o
}

/// The Part an instance places.
pub fn part_of<'a>(d: &'a ProjectData, inst: &PartInstance) -> Option<&'a PartDef> {
    d.parts.iter().find(|p| p.id == inst.part)
}

/// The Part a shape belongs to, by the shape's id.
pub fn part_of_shape(d: &ProjectData, shape: u64) -> Option<&PartDef> {
    d.parts
        .iter()
        .find(|p| p.loops.iter().any(|l| l.id == shape))
}

/// The instance with this id.
pub fn instance(d: &ProjectData, id: u64) -> Option<&PartInstance> {
    d.instances.iter().find(|i| i.id == id)
}

/// The bounding box (mm) of an instance's shapes on the stock.
pub fn part_bbox(d: &ProjectData, inst: &PartInstance) -> Option<[f64; 4]> {
    let p = part_of(d, inst)?;
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    let mut any = false;
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for l in &p.loops {
        for pt in l.pts.chunks_exact(2) {
            let lx = pt[0] as f64 / S;
            let ly = pt[1] as f64 / S;
            let x = if inst.mirror { -lx } else { lx };
            let wx = to_i(inst.x + x * c - ly * s);
            let wy = to_i(inst.y + x * s + ly * c);
            x0 = x0.min(wx);
            x1 = x1.max(wx);
            y0 = y0.min(wy);
            y1 = y1.max(wy);
            any = true;
        }
    }
    any.then_some([x0 as f64 / S, y0 as f64 / S, x1 as f64 / S, y1 as f64 / S])
}

fn bbox_of_instances(d: &ProjectData, ids: &BTreeSet<u64>) -> Option<[f64; 4]> {
    d.instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .filter_map(|i| part_bbox(d, i))
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

/// The instances of each Part that are cut (not skipped).
fn cut_instances(d: &ProjectData, part: u64) -> usize {
    d.instances
        .iter()
        .filter(|i| i.part == part && !i.skip)
        .count()
}

/// Make Part: moves the shapes `sel` (and the text or import groups they use) into a new Part centred at their joint bounding box
/// centre (rounded to 1/1000 mm, so the move is exact), places one instance there, and returns the instance's id. The shapes keep
/// their ids and operations; their manual tabs become the Part's tabs. Nothing happens when the selection is empty or locked.
pub fn make_part(d: &mut ProjectData, sel: &BTreeSet<u64>, name: &str) -> Option<u64> {
    if crate::why::make_part(d, sel).is_some() {
        return None;
    }
    let pos = crate::ids::positions(d, sel);
    let b = shapes::bbox_many(pos.iter().map(|&i| &d.loops[i]))?;
    let c = [
        ((b[0] + b[2]) / 2.0 * S).round() / S,
        ((b[1] + b[3]) / 2.0 * S).round() / S,
    ];
    let ci = [to_i(c[0]), to_i(c[1])];
    let moved: BTreeSet<u64> = pos.iter().map(|&i| d.loops[i].id).collect();
    // the manual tabs on the shapes go into the Part, at their place relative to its origin
    let mut tabs = Vec::new();
    for o in d.ops.iter_mut() {
        let Some(v) = o.p.tab_pts.as_mut() else {
            continue;
        };
        for t in v.iter().filter(|t| moved.contains(&t.s)) {
            if let Some((p, _)) = shapes::tab_resolve(&d.loops, o.id, t) {
                tabs.push(PartTabPt {
                    op: o.id,
                    s: t.s,
                    x: p[0] - c[0],
                    y: p[1] - c[1],
                });
            }
        }
        v.retain(|t| !moved.contains(&t.s));
    }
    let mut loops = Vec::with_capacity(pos.len());
    for &i in pos.iter().rev() {
        loops.push(d.loops.remove(i));
    }
    loops.reverse();
    for l in loops.iter_mut() {
        l.arr = None;
        for q in l.pts.chunks_exact_mut(2) {
            q[0] -= ci[0];
            q[1] -= ci[1];
        }
    }
    // a text or import group goes with its shapes; one that other shapes still use is copied
    let mut groups = Vec::new();
    let used: BTreeSet<i64> = loops.iter().filter_map(|l| l.grp).collect();
    for g in used {
        let Some(k) = d.groups.iter().position(|x| x.id == g) else {
            continue;
        };
        let mut grp = if d.loops.iter().any(|l| l.grp == Some(g)) {
            d.groups[k].clone()
        } else {
            d.groups.remove(k)
        };
        // a text that follows a path keeps it beside its letters, in the Part's coordinates
        if let Some(t) = grp.text.as_mut() {
            for q in t.path.iter_mut() {
                *q = [q[0] - c[0], q[1] - c[1]];
            }
        }
        groups.push(grp);
    }
    let name = if name.trim().is_empty() {
        tr_f("Part {n}", &[("n", &(d.parts.len() + 1))])
    } else {
        name.trim().to_string()
    };
    d.parts.push(PartDef {
        id: 0,
        name,
        loops,
        groups,
        tabs,
    });
    let part = crate::ids::fresh(d);
    if let Some(p) = d.parts.last_mut() {
        p.id = part;
    }
    d.instances.push(PartInstance {
        id: 0,
        part,
        x: c[0],
        y: c[1],
        ..PartInstance::default()
    });
    let inst = crate::ids::fresh(d);
    if let Some(i) = d.instances.last_mut() {
        i.id = inst;
    }
    crate::arrays::prune(d);
    Some(inst)
}

/// A new instance of the same Part as instance `id`, moved by `(dx, dy)` mm; returns its id. Not an original of a live array, not
/// locked.
pub fn duplicate_instance(d: &mut ProjectData, id: u64, dx: f64, dy: f64) -> Option<u64> {
    let mut i = instance(d, id)?.clone();
    i.x += dx;
    i.y += dy;
    i.arr = None;
    i.lock = false;
    i.id = 0;
    d.instances.push(i);
    let n = crate::ids::fresh(d);
    if let Some(i) = d.instances.last_mut() {
        i.id = n;
    }
    Some(n)
}

/// Mirrors the instances `ids` in place about the centre of their joint bounding box (rule 3 of the placement rules). Locked
/// instances stay. True when something changed.
pub fn mirror_instances(d: &mut ProjectData, ids: &BTreeSet<u64>, left_right: bool) -> bool {
    let Some(b) = bbox_of_instances(d, ids) else {
        return false;
    };
    let c = if left_right {
        (b[0] + b[2]) / 2.0
    } else {
        (b[1] + b[3]) / 2.0
    };
    let mut changed = false;
    for i in d
        .instances
        .iter_mut()
        .filter(|i| ids.contains(&i.id) && !i.lock)
    {
        mirror_placement(i, left_right, c);
        changed = true;
    }
    changed
}

/// Mirror-copy of instances: new instances of the same Parts, mirrored about a line `gap / 2` beyond the instances' right edge (left
/// to right) or top edge (top to bottom), as `shapes::mirror_copy_selection` does for plain shapes. Returns the new ids.
pub fn mirror_copy_instances(
    d: &mut ProjectData,
    ids: &BTreeSet<u64>,
    left_right: bool,
    gap: f64,
) -> Vec<u64> {
    let Some(b) = bbox_of_instances(d, ids) else {
        return vec![];
    };
    let gap = if gap.is_finite() { gap.max(0.0) } else { 0.0 };
    let axis = if left_right {
        b[2] + gap / 2.0
    } else {
        b[3] + gap / 2.0
    };
    let copies: Vec<PartInstance> = d
        .instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .cloned()
        .collect();
    let mut out = Vec::with_capacity(copies.len());
    for mut i in copies {
        mirror_placement(&mut i, left_right, axis);
        i.arr = None;
        i.lock = false;
        i.id = 0;
        d.instances.push(i);
        let n = crate::ids::fresh(d);
        if let Some(i) = d.instances.last_mut() {
            i.id = n;
        }
        out.push(n);
    }
    out
}

/// Make unique: a copy of the Part of the instances `ids` (new ids for it and its shapes, named "<name> (copy)"), which those
/// instances then place. Operations stay attached. Returns the new Part's id; nothing happens when the instances place different
/// Parts or none.
pub fn make_unique(d: &mut ProjectData, ids: &BTreeSet<u64>) -> Option<u64> {
    let parts: BTreeSet<u64> = d
        .instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .map(|i| i.part)
        .collect();
    if parts.len() != 1 {
        return None;
    }
    let old = *parts.iter().next()?;
    let mut p = d.parts.iter().find(|p| p.id == old)?.clone();
    p.name = tr_f("{name} (copy)", &[("name", &p.name)]);
    p.id = 0;
    let old_ids: Vec<u64> = p.loops.iter().map(|l| l.id).collect();
    for l in p.loops.iter_mut() {
        l.id = 0;
    }
    d.parts.push(p);
    let id = crate::ids::fresh(d);
    if let Some(p) = d.parts.last_mut() {
        p.id = id;
    }
    let mut map = HashMap::new();
    for (k, old_shape) in old_ids.into_iter().enumerate() {
        let new = crate::ids::fresh(d);
        if let Some(p) = d.parts.last_mut() {
            p.loops[k].id = new;
        }
        map.insert(old_shape, new);
    }
    if let Some(p) = d.parts.last_mut() {
        for t in p.tabs.iter_mut() {
            if let Some(&s) = map.get(&t.s) {
                t.s = s;
            }
        }
    }
    for i in d.instances.iter_mut().filter(|i| ids.contains(&i.id)) {
        i.part = id;
    }
    Some(id)
}

/// Break into shapes: replaces instance `id` with its placed shapes as top-level shapes of their own (fresh ids), turns its Part's
/// active manual tabs into tabs on them, and copies the Part's groups with fresh ids (a text on a mirrored instance becomes plain
/// outlines, since its letters read backwards; on an unmirrored one its path moves with it). A Part left without instances goes.
/// Returns the new shapes' ids.
pub fn break_into_shapes(d: &mut ProjectData, id: u64) -> Vec<u64> {
    let Some(inst) = instance(d, id).cloned() else {
        return vec![];
    };
    let Some(part) = part_of(d, &inst).cloned() else {
        return vec![];
    };
    let mut gmap: HashMap<i64, i64> = HashMap::new();
    for g in &part.groups {
        let mut g = g.clone();
        let nid = d.groups.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        gmap.insert(g.id, nid);
        g.id = nid;
        g.locked = false;
        if inst.mirror {
            g.text = None;
        } else if let Some(t) = g.text.as_mut() {
            for q in t.path.iter_mut() {
                *q = to_world(&inst, *q);
            }
        }
        d.groups.push(g);
    }
    let mut gc = shapes::GroupCopies::new(&d.loops);
    let mut map: HashMap<u64, u64> = HashMap::new();
    let mut out = Vec::with_capacity(part.loops.len());
    for pl in &part.loops {
        let mut l = shape_world(&inst, pl);
        gc.apply(&mut l);
        l.grp = pl.grp.and_then(|g| gmap.get(&g).copied());
        d.loops.push(l);
        let n = crate::ids::fresh(d);
        if let Some(l) = d.loops.last_mut() {
            l.id = n;
        }
        map.insert(pl.id, n);
        out.push(n);
    }
    for o in d.ops.iter_mut() {
        if !o.p.tabs {
            continue;
        }
        let Some(v) = o.p.tab_pts.as_mut() else {
            continue;
        };
        for t in part.tabs.iter().filter(|t| t.op == o.id) {
            let Some(&s) = map.get(&t.s) else { continue };
            if let Some(a) = shapes::tab_anchor(&d.loops, s, to_world(&inst, [t.x, t.y])) {
                v.push(a);
            }
        }
    }
    d.instances.retain(|i| i.id != id);
    cleanup_orphans(d);
    crate::arrays::prune(d);
    out
}

/// Removes the Parts no instance places.
pub fn cleanup_orphans(d: &mut ProjectData) {
    let used: HashSet<u64> = d.instances.iter().map(|i| i.part).collect();
    d.parts.retain(|p| used.contains(&p.id));
}

/// Makes the Part references point at something that exists (after undo, redo or a deleted operation): instances of a Part that
/// is gone go, a Part's shapes lose operations that are gone (`ops` are the project's operation ids), its tabs on shapes or
/// operations that are gone (or no longer linked) go, and Parts without instances go.
pub fn repair_refs(d: &mut ProjectData, ops: &[OperationId]) {
    let parts: HashSet<u64> = d.parts.iter().map(|p| p.id).collect();
    d.instances.retain(|i| parts.contains(&i.part));
    for p in d.parts.iter_mut() {
        for l in p.loops.iter_mut() {
            l.ops.retain(|id| id.get() != 0 && ops.contains(id));
            l.ops.sort_unstable();
            l.ops.dedup();
        }
        let live: HashMap<u64, &LoopData> = p.loops.iter().map(|l| (l.id, l)).collect();
        p.tabs
            .retain(|t| live.get(&t.s).is_some_and(|l| l.uses_operation(t.op)));
    }
    cleanup_orphans(d);
}

/// The inlay operations that cannot be cut because their shapes are repeated: an Inlay pocket or plug on a shape of a Part with
/// more than one instance that is cut, or on an original of a live array with more than one cell. A plug is made for one placement
/// of the pocket, so the copies must be made shapes of their own first. One note per operation, naming it and the Part or array.
pub fn inlay_conflicts(d: &ProjectData) -> Vec<String> {
    let mut out = Vec::new();
    for o in d
        .ops
        .iter()
        .filter(|o| matches!(o.p.kind, OpKind::Inlay | OpKind::Plug))
    {
        let op = crate::objects::operation_name(o);
        if let Some(p) = d
            .parts
            .iter()
            .find(|p| p.loops.iter().any(|l| d.op_cuts(o, l)) && cut_instances(d, p.id) > 1)
        {
            out.push(tr_f("{op}: inlay on part '{part}' ({n} instances): break the instances into shapes first (right-click → Break into shapes).",
                &[("op", &op), ("part", &p.name), ("n", &cut_instances(d, p.id))]));
            continue;
        }
        let arrays: BTreeSet<i64> = d
            .loops
            .iter()
            .filter(|l| d.op_cuts(o, l))
            .filter_map(|l| l.arr)
            .collect();
        if let Some(g) = d
            .arrays
            .iter()
            .find(|g| arrays.contains(&g.id) && g.cell_count() > 1)
        {
            out.push(tr_f("{op}: inlay on a live array ({n} copies): flatten the array first (Array → Flatten).", &[("op", &op), ("n", &g.cell_count())]));
        }
    }
    out
}

/// Why an inlay cannot be made on the selection `sel` (ids of shapes or Part shapes): a shape of it is repeated by a Part with more
/// than one cut instance or by a live array with more than one cell.
pub fn inlay_refused(d: &ProjectData, sel: &BTreeSet<u64>) -> Option<&'static str> {
    let in_part = d
        .parts
        .iter()
        .any(|p| p.loops.iter().any(|l| sel.contains(&l.id)) && cut_instances(d, p.id) > 1);
    if in_part {
        return Some(crate::i18n::n_(
            "An inlay needs one placement: break the part's instances into shapes first",
        ));
    }
    let in_array = d
        .loops
        .iter()
        .filter(|l| sel.contains(&l.id))
        .filter_map(|l| l.arr)
        .any(|a| d.arrays.iter().any(|g| g.id == a && g.cell_count() > 1));
    in_array.then_some(crate::i18n::n_(
        "An inlay needs one placement: flatten the live array first",
    ))
}

/// The manual tab of a Part as an ordinary tab on an expanded shape `l` (whose id it takes) of instance `inst`.
pub fn tab_on(inst: &PartInstance, t: &PartTabPt, l: &LoopData) -> Option<TabPt> {
    shapes::tab_anchor(std::slice::from_ref(l), l.id, to_world(inst, [t.x, t.y]))
}

// ---------- instances in the Design step ----------

/// The joint bounding box (mm) of the selection: its top-level shapes and its instances.
pub fn selection_bbox(d: &ProjectData, sel: &BTreeSet<u64>) -> Option<[f64; 4]> {
    let shapes = shapes::bbox_many(d.loops.iter().filter(|l| sel.contains(&l.id)));
    let insts = bbox_of_instances(d, sel);
    match (shapes, insts) {
        (Some(a), Some(b)) => Some([
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]),
        (a, b) => a.or(b),
    }
}

/// The instances of the selection, by id, in project order.
pub fn selected_instances(d: &ProjectData, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    d.instances
        .iter()
        .filter(|i| sel.contains(&i.id))
        .map(|i| i.id)
        .collect()
}

/// Moves the selection by `(dx, dy)` mm: its shapes and its unlocked instances (a whole instance moves, its Part stays as it is).
pub fn translate_selection(d: &mut ProjectData, sel: &BTreeSet<u64>, dx: f64, dy: f64) {
    for l in d.loops.iter_mut().filter(|l| sel.contains(&l.id)) {
        shapes::translate(l, dx, dy);
    }
    for i in d
        .instances
        .iter_mut()
        .filter(|i| sel.contains(&i.id) && !i.lock)
    {
        i.x += dx;
        i.y += dy;
    }
}

/// Turns the unlocked instances `ids` by `deg` degrees (counter-clockwise) about `c`: the origin goes round, the rotation adds up.
pub fn rotate_instances(d: &mut ProjectData, ids: &BTreeSet<u64>, c: [f64; 2], deg: f64) -> bool {
    let (s, k) = deg.to_radians().sin_cos();
    let mut changed = false;
    for i in d
        .instances
        .iter_mut()
        .filter(|i| ids.contains(&i.id) && !i.lock)
    {
        let (x, y) = (i.x - c[0], i.y - c[1]);
        i.x = c[0] + x * k - y * s;
        i.y = c[1] + x * s + y * k;
        i.rot_deg = canonical_rot(i.rot_deg + deg);
        changed = true;
    }
    changed
}

/// Deletes the instances `ids` (locked ones too: the caller asks first); a Part left without instances goes with them.
pub fn delete_instances(d: &mut ProjectData, ids: &BTreeSet<u64>) -> bool {
    let before = d.instances.len();
    d.instances.retain(|i| !ids.contains(&i.id));
    if d.instances.len() == before {
        return false;
    }
    cleanup_orphans(d);
    crate::arrays::prune(d);
    true
}

/// Duplicates of the instances `ids`, moved by `(dx, dy)` mm; returns their ids.
pub fn duplicate_instances(d: &mut ProjectData, ids: &BTreeSet<u64>, dx: f64, dy: f64) -> Vec<u64> {
    let ids: Vec<u64> = d
        .instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .map(|i| i.id)
        .collect();
    ids.into_iter()
        .filter_map(|id| duplicate_instance(d, id, dx, dy))
        .collect()
}

/// Sets `skip` (not cut) on the instances `ids`. True when something changed.
pub fn set_skip(d: &mut ProjectData, ids: &BTreeSet<u64>, skip: bool) -> bool {
    let mut changed = false;
    for i in d.instances.iter_mut().filter(|i| ids.contains(&i.id)) {
        changed |= i.skip != skip;
        i.skip = skip;
    }
    changed
}

/// The instance under the point `p` (mm), within `tol`: the instance whose drawn shape (`expand::for_display`) is nearest, a live-array
/// copy of an instance picking its original. Hidden instances are not drawn, so not picked.
pub fn pick_instance(d: &ProjectData, p: [f64; 2], tol: f64) -> Option<u64> {
    pick_feature(d, p, tol).map(|(_, i)| i)
}

/// The instances inside (or, with `touch`, touching) the box `r` (mm), hidden and locked ones left out.
pub fn instances_in_box(d: &ProjectData, r: [f64; 4], touch: bool) -> Vec<u64> {
    d.instances
        .iter()
        .filter(|i| !i.hide && !i.lock)
        .filter(|i| {
            part_of(d, i).is_some_and(|p| {
                let placed: Vec<LoopData> = p.loops.iter().map(|l| shape_world(i, l)).collect();
                if touch {
                    placed.iter().any(|l| shapes::touches_box(l, r))
                } else {
                    !placed.is_empty() && placed.iter().all(|l| shapes::inside_box(l, r))
                }
            })
        })
        .map(|i| i.id)
        .collect()
}

/// The inverse of [`shape_world`]: a shape placed by `inst` brought back into the Part's own coordinates.
pub fn shape_local(inst: &PartInstance, l: &LoopData) -> LoopData {
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    let to_l = |w: [f64; 2]| {
        let (dx, dy) = (w[0] - inst.x, w[1] - inst.y);
        let x = dx * c + dy * s;
        let y = -dx * s + dy * c;
        [if inst.mirror { -x } else { x }, y]
    };
    let start = l
        .start
        .and_then(|f| shapes::point_at_fraction(l, f))
        .map(to_l);
    let mut o = l.clone();
    for pt in o.pts.chunks_exact_mut(2) {
        let w = to_l([pt[0] as f64 / S, pt[1] as f64 / S]);
        pt[0] = to_i(w[0]);
        pt[1] = to_i(w[1]);
    }
    if inst.mirror && o.closed() && o.pts.len() / 2 > 2 {
        reverse_pairs_in_place(&mut o.pts);
    }
    if let Some(p) = start {
        o.start = shapes::fraction_at(&o, p).map(|(f, _)| f).or(o.start);
    }
    if !quarter_turn(inst.rot_deg) {
        o.rc = None;
        o.el = None;
    }
    o.arr = None;
    o
}

/// In-place Part editing: the project the editor works on while instance `inst` is opened. Its shapes are the Part's, placed as
/// the instance places them and keeping their ids, its groups the Part's, and its manual tabs the Part's tabs on them; the rest of
/// the drawing, the other Parts and the arrays are left out, while the operations, tools, stock and layers stay. Every tool works on
/// it as on a drawing of its own; [`commit_session`] writes it back into the Part.
pub fn edit_session(d: &ProjectData, inst: u64) -> Option<ProjectData> {
    let i = instance(d, inst)?.clone();
    let p = part_of(d, &i)?.clone();
    let mut s = d.clone();
    s.loops = p.loops.iter().map(|l| shape_world(&i, l)).collect();
    s.groups = p.groups.clone();
    for g in s.groups.iter_mut() {
        if let Some(t) = g.text.as_mut() {
            for q in t.path.iter_mut() {
                *q = to_world(&i, *q);
            }
        }
    }
    for o in s.ops.iter_mut() {
        let Some(v) = o.p.tab_pts.as_mut() else {
            continue;
        };
        v.clear();
        for t in p.tabs.iter().filter(|t| t.op == o.id) {
            if let Some(l) = s.loops.iter().find(|l| l.id == t.s) {
                if let Some(a) = tab_on(&i, t, l) {
                    v.push(a);
                }
            }
        }
    }
    s.parts.clear();
    s.instances.clear();
    s.arrays.clear();
    Some(s)
}

/// Writes the edited project `sub` (from [`edit_session`] for instance `inst`) back: the Part's shapes, groups and tabs, in its own
/// coordinates, then the operations and layers (the project's own manual tabs kept). A Part left with no shape goes with its
/// instances. False when the instance is gone.
pub fn commit_session(d: &mut ProjectData, inst: u64, sub: &ProjectData) -> bool {
    let Some(i) = instance(d, inst).cloned() else {
        return false;
    };
    let Some(k) = d.parts.iter().position(|p| p.id == i.part) else {
        return false;
    };
    let loops: Vec<LoopData> = sub
        .loops
        .iter()
        .map(|l| {
            let mut o = shape_local(&i, l);
            o.grp = l.grp;
            o
        })
        .collect();
    let used: BTreeSet<i64> = loops.iter().filter_map(|l| l.grp).collect();
    let mut groups: Vec<_> = sub
        .groups
        .iter()
        .filter(|g| used.contains(&g.id))
        .cloned()
        .collect();
    for g in groups.iter_mut() {
        if let Some(t) = g.text.as_mut() {
            for q in t.path.iter_mut() {
                *q = to_local(&i, *q);
            }
        }
    }
    let mut tabs = Vec::new();
    for o in &sub.ops {
        for t in o.p.tab_pts.iter().flatten() {
            if let Some((w, _)) = shapes::tab_resolve(&sub.loops, o.id, t) {
                let q = to_local(&i, w);
                tabs.push(PartTabPt {
                    op: o.id,
                    s: t.s,
                    x: q[0],
                    y: q[1],
                });
            }
        }
    }
    let part = &mut d.parts[k];
    part.loops = loops;
    part.groups = groups;
    part.tabs = tabs;
    // the operations as the editor left them, each keeping the project's own manual tabs (on shapes outside the Part)
    let mut ops = sub.ops.clone();
    for o in ops.iter_mut() {
        let own = d
            .ops
            .iter()
            .find(|x| x.id == o.id)
            .and_then(|x| x.p.tab_pts.clone());
        o.p.tab_pts = match (o.p.tab_pts.is_some(), own) {
            (true, Some(v)) => Some(v),
            (true, None) => Some(vec![]),
            (false, _) => None,
        };
    }
    d.ops = ops;
    d.oid = d.oid.max(sub.oid);
    d.layers = sub.layers.clone();
    d.active_layer = sub.active_layer;
    d.sid = d.sid.max(sub.sid);
    if d.parts[k].loops.is_empty() {
        let id = d.parts[k].id;
        d.instances.retain(|x| x.part != id);
        cleanup_orphans(d);
        crate::arrays::prune(d);
    }
    true
}

/// What the canvas shows around an open Part while instance `inst` is edited as `sub`: the rest of the drawing (the top-level
/// shapes of `main`) and every other placement, of this Part (live, from `sub`) and of the others. The edited instance itself is
/// `sub`'s own shapes, so it is left out.
pub fn session_ghosts(main: &ProjectData, inst: u64, sub: &ProjectData) -> Vec<LoopData> {
    let mut now = main.clone();
    commit_session(&mut now, inst, sub);
    let shown = crate::expand::for_display(&now);
    let mut out: Vec<LoopData> = now
        .loops
        .iter()
        .filter(|l| !now.shape_hidden(l))
        .cloned()
        .collect();
    out.extend(
        shown
            .shapes
            .into_iter()
            .zip(shown.refs)
            .filter(|(_, r)| !(r.instance == Some(inst) && r.cell.is_none()))
            .map(|(l, _)| l),
    );
    out
}

// ---------- Part features in the Operations step ----------

/// Conservative world-space AABB for a Part's local bounding box under `inst`, padded by 0.002 mm
/// to strictly enclose 1/1000 mm integer rounding in `shape_world`.
fn inst_world_aabb(inst: &PartInstance, local_bb: [f64; 4]) -> [f64; 4] {
    let (s, c) = inst.rot_deg.to_radians().sin_cos();
    let corners = [
        [local_bb[0], local_bb[1]],
        [local_bb[2], local_bb[1]],
        [local_bb[2], local_bb[3]],
        [local_bb[0], local_bb[3]],
    ];
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for [lx, ly] in corners {
        let x = if inst.mirror { -lx } else { lx };
        let wx = inst.x + x * c - ly * s;
        let wy = inst.y + x * s + ly * c;
        x0 = x0.min(wx);
        x1 = x1.max(wx);
        y0 = y0.min(wy);
        y1 = y1.max(wy);
    }
    [x0 - 0.002, y0 - 0.002, x1 + 0.002, y1 + 0.002]
}

#[inline]
fn point_to_aabb_dist_sq(p: [f64; 2], b: [f64; 4]) -> f64 {
    let dx = if p[0] < b[0] {
        b[0] - p[0]
    } else if p[0] > b[2] {
        p[0] - b[2]
    } else {
        0.0
    };
    let dy = if p[1] < b[1] {
        b[1] - p[1]
    } else if p[1] > b[3] {
        p[1] - b[3]
    } else {
        0.0
    };
    dx * dx + dy * dy
}

/// The feature under the point `p` (mm), within `tol`: the Part shape's id and the instance it was picked on, from what is drawn
/// (`expand::for_display`). A live-array copy of an instance picks on its original.
pub fn pick_feature(d: &ProjectData, p: [f64; 2], tol: f64) -> Option<(u64, u64)> {
    if d.instances.is_empty() || !p[0].is_finite() || !p[1].is_finite() {
        return None;
    }
    let local_bbs: Vec<(u64, Option<[f64; 4]>)> = d
        .parts
        .iter()
        .map(|part| {
            let bb = shapes::bbox_many(part.loops.iter().filter(|l| !d.shape_hidden(l)));
            (part.id, bb)
        })
        .collect();
    let part_local_bb = |pid: u64| {
        local_bbs
            .iter()
            .find(|(id, _)| *id == pid)
            .and_then(|(_, b)| *b)
    };

    let arrayed;
    let placed: Vec<(&PartInstance, &PartDef, [f64; 4])> = if d.arrays.is_empty() {
        d.instances
            .iter()
            .filter(|i| !i.hide)
            .filter_map(|i| {
                let part = part_of(d, i)?;
                let lbb = part_local_bb(part.id)?;
                Some((i, part, inst_world_aabb(i, lbb)))
            })
            .collect()
    } else {
        arrayed = crate::expand::placements(d);
        arrayed
            .iter()
            .filter(|(i, _)| !i.hide)
            .filter_map(|(i, _)| {
                let part = part_of(d, i)?;
                let lbb = part_local_bb(part.id)?;
                Some((i, part, inst_world_aabb(i, lbb)))
            })
            .collect()
    };
    if placed.is_empty() {
        return None;
    }

    let prune_tol = tol.is_finite() && p[0].abs().max(p[1].abs()) < 1e100;
    let mut best_edge: Option<(u64, u64, f64)> = None;
    if !(prune_tol && tol < 0.0) {
        for &(inst, part, wb) in &placed {
            if prune_tol {
                let limit = best_edge.map_or(tol, |(_, _, bd)| bd);
                if point_to_aabb_dist_sq(p, wb) > limit * limit + 1e-9 {
                    continue;
                }
            }
            for pl in part.loops.iter().filter(|l| !d.shape_hidden(l)) {
                let w = shape_world(inst, pl);
                let dist = shapes::dist_to_loop(&w, p);
                if dist <= tol && best_edge.is_none_or(|(_, _, bd)| dist < bd) {
                    best_edge = Some((pl.id, inst.id, dist));
                }
            }
        }
    }
    if let Some((shape_id, inst_id, _)) = best_edge {
        return Some((shape_id, inst_id));
    }

    let mut best_inner: Option<(u64, u64, f64)> = None;
    for &(inst, part, wb) in &placed {
        if p[0] < wb[0] || p[0] > wb[2] || p[1] < wb[1] || p[1] > wb[3] {
            continue;
        }
        for pl in part
            .loops
            .iter()
            .filter(|l| l.closed() && !d.shape_hidden(l))
        {
            let w = shape_world(inst, pl);
            let Some(b) = shapes::bbox(&w) else { continue };
            if p[0] < b[0] || p[0] > b[2] || p[1] < b[1] || p[1] > b[3] {
                continue;
            }
            let area = (b[2] - b[0]) * (b[3] - b[1]);
            if best_inner.is_some_and(|(_, _, a)| area >= a) {
                continue;
            }
            if shapes::point_in_loop(&w, p) {
                best_inner = Some((pl.id, inst.id, area));
            }
        }
    }
    best_inner.map(|(shape_id, inst_id, _)| (shape_id, inst_id))
}

/// The features (Part shape ids) placed inside (or, with `touch`, touching) the box `r` on any shown instance.
pub fn features_in_box(d: &ProjectData, r: [f64; 4], touch: bool) -> Vec<u64> {
    let mut out = BTreeSet::new();
    for i in d.instances.iter().filter(|i| !i.hide) {
        let Some(p) = part_of(d, i) else { continue };
        for l in p.loops.iter().filter(|l| !d.shape_hidden(l)) {
            let w = shape_world(i, l);
            if if touch {
                shapes::touches_box(&w, r)
            } else {
                shapes::inside_box(&w, r)
            } {
                out.insert(l.id);
            }
        }
    }
    out.into_iter().collect()
}

/// The Part shapes an operation edit reaches: the Part shapes in `sel`, and every shape of the Part of an instance in `sel`.
pub fn feature_ids(d: &ProjectData, sel: &BTreeSet<u64>) -> BTreeSet<u64> {
    let whole: BTreeSet<u64> = d
        .instances
        .iter()
        .filter(|i| sel.contains(&i.id))
        .map(|i| i.part)
        .collect();
    let whole = &whole;
    d.parts
        .iter()
        .flat_map(|p| {
            p.loops
                .iter()
                .filter(move |l| whole.contains(&p.id) || sel.contains(&l.id))
                .map(|l| l.id)
        })
        .collect()
}

/// How many placements a feature has: the instances of its Part (`None` when `shape` is not a Part shape).
pub fn feature_instances(d: &ProjectData, shape: u64) -> Option<usize> {
    let p = part_of_shape(d, shape)?;
    Some(d.instances.iter().filter(|i| i.part == p.id).count())
}

/// What the status bar says of a selection that holds features of placed Parts: "Part feature · 3 instances", or "2 part features ·
/// 3 instances" (the instances of the Parts they belong to). `None` when the selection holds none.
pub fn feature_label(d: &ProjectData, sel: &BTreeSet<u64>) -> Option<String> {
    use crate::i18n::tr_nf;
    let picked: Vec<u64> = d
        .parts
        .iter()
        .filter(|p| p.loops.iter().any(|l| sel.contains(&l.id)))
        .map(|p| p.id)
        .collect();
    if picked.is_empty() {
        return None;
    }
    let k = d
        .parts
        .iter()
        .flat_map(|p| p.loops.iter())
        .filter(|l| sel.contains(&l.id))
        .count();
    let n = d
        .instances
        .iter()
        .filter(|i| picked.contains(&i.part))
        .count();
    Some(if k == 1 {
        tr_nf(
            n as u64,
            "Part feature · {n} instance",
            "Part feature · {n} instances",
            &[],
        )
    } else {
        tr_nf(
            n as u64,
            "{k} part features · {n} instance",
            "{k} part features · {n} instances",
            &[("k", &k)],
        )
    })
}

/// The Part shape `shape` as instance `inst` places it.
pub fn feature_world(d: &ProjectData, shape: u64, inst: u64) -> Option<LoopData> {
    let i = instance(d, inst)?;
    let l = part_of(d, i)?.loops.iter().find(|l| l.id == shape)?;
    Some(shape_world(i, l))
}

/// Sets the start point of Part shape `shape` where the pointer `w` (mm) meets it on instance `inst`: the point is brought into
/// the Part's coordinates, so every instance starts at the same place of its outline. True when changed.
pub fn set_feature_start(d: &mut ProjectData, shape: u64, inst: u64, w: [f64; 2]) -> bool {
    let Some(i) = instance(d, inst).cloned() else {
        return false;
    };
    let local = to_local(&i, w);
    let Some(l) = d
        .parts
        .iter_mut()
        .filter(|p| p.id == i.part)
        .flat_map(|p| p.loops.iter_mut())
        .find(|l| l.id == shape)
    else {
        return false;
    };
    let Some((f, _)) = shapes::fraction_at(l, local) else {
        return false;
    };
    if l.start.is_some_and(|s| (s - f).abs() < 1e-6) {
        return false;
    }
    l.start = Some(f);
    true
}

/// Puts the start point of Part shape `shape` back to automatic. True when changed.
pub fn reset_feature_start(d: &mut ProjectData, shape: u64) -> bool {
    d.parts
        .iter_mut()
        .flat_map(|p| p.loops.iter_mut())
        .find(|l| l.id == shape)
        .is_some_and(|l| l.start.take().is_some())
}

/// A manual tab of a Part, where one placement shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedTab {
    pub part: u64,
    /// Index into the Part's `tabs`.
    pub index: usize,
    pub instance: u64,
    pub at: [f64; 2],
}

/// Every manual tab of operation `op` on Part shapes, on every shown instance.
pub fn placed_tabs(d: &ProjectData, op: OperationId) -> Vec<PlacedTab> {
    let mut out = vec![];
    for i in d.instances.iter().filter(|i| !i.hide) {
        let Some(p) = part_of(d, i) else { continue };
        for (index, t) in p.tabs.iter().enumerate().filter(|(_, t)| t.op == op) {
            let Some(l) = p
                .loops
                .iter()
                .find(|l| l.id == t.s && l.uses_operation(op) && l.closed())
            else {
                continue;
            };
            if let Some((q, _, _)) =
                shapes::nearest_on_loop(&shape_world(i, l), to_world(i, [t.x, t.y]))
            {
                out.push(PlacedTab {
                    part: p.id,
                    index,
                    instance: i.id,
                    at: q,
                });
            }
        }
    }
    out
}

/// The closed Part shape of operation `op` nearest to `w` on a shown instance: (shape, instance, point on it, distance).
pub fn nearest_feature(
    d: &ProjectData,
    op: OperationId,
    w: [f64; 2],
) -> Option<(u64, u64, [f64; 2], f64)> {
    d.instances
        .iter()
        .filter(|i| !i.hide)
        .filter_map(|i| part_of(d, i).map(|p| (i, p)))
        .flat_map(|(i, p)| {
            p.loops
                .iter()
                .filter(|l| l.uses_operation(op) && l.closed() && l.pt.is_none())
                .filter_map(move |l| {
                    shapes::nearest_on_loop(&shape_world(i, l), w)
                        .map(|(q, dist, _)| (l.id, i.id, q, dist))
                })
        })
        .min_by(|a, b| a.3.total_cmp(&b.3))
}

/// The local point of `shape` (of the Part instance `inst` places) nearest to world point `w`.
fn local_on(d: &ProjectData, shape: u64, inst: u64, w: [f64; 2]) -> Option<(u64, [f64; 2])> {
    let i = instance(d, inst)?;
    let p = part_of(d, i)?;
    let l = p.loops.iter().find(|l| l.id == shape)?;
    shapes::nearest_on_loop(l, to_local(i, w)).map(|(q, _, _)| (p.id, q))
}

/// Adds a manual tab of operation `op` on Part shape `shape` where `w` meets it on instance `inst`: every instance gets it.
pub fn add_part_tab(
    d: &mut ProjectData,
    op: OperationId,
    shape: u64,
    inst: u64,
    w: [f64; 2],
) -> bool {
    let Some((part, q)) = local_on(d, shape, inst, w) else {
        return false;
    };
    let Some(p) = d.parts.iter_mut().find(|p| p.id == part) else {
        return false;
    };
    p.tabs.push(PartTabPt {
        op,
        s: shape,
        x: q[0],
        y: q[1],
    });
    true
}

/// Moves tab `index` of Part `part` to where `w` meets Part shape `shape` on instance `inst`.
pub fn move_part_tab(
    d: &mut ProjectData,
    part: u64,
    index: usize,
    shape: u64,
    inst: u64,
    w: [f64; 2],
) -> bool {
    let Some((p_id, q)) = local_on(d, shape, inst, w) else {
        return false;
    };
    if p_id != part {
        return false;
    }
    let Some(t) = d
        .parts
        .iter_mut()
        .find(|p| p.id == part)
        .and_then(|p| p.tabs.get_mut(index))
    else {
        return false;
    };
    if (t.x - q[0]).abs() < 1e-9 && (t.y - q[1]).abs() < 1e-9 && t.s == shape {
        return false;
    }
    *t = PartTabPt {
        op: t.op,
        s: shape,
        x: q[0],
        y: q[1],
    };
    true
}

/// Removes tab `index` of Part `part`.
pub fn remove_part_tab(d: &mut ProjectData, part: u64, index: usize) -> bool {
    d.parts.iter_mut().find(|p| p.id == part).is_some_and(|p| {
        if index < p.tabs.len() {
            p.tabs.remove(index);
            true
        } else {
            false
        }
    })
}

/// The manual tabs of operation `op` that the Parts hold (one per tab, not per placement).
pub fn part_tab_count(d: &ProjectData, op: OperationId) -> usize {
    d.parts
        .iter()
        .flat_map(|p| &p.tabs)
        .filter(|t| t.op == op)
        .count()
}

/// Starts manual tabs of operation `op` on the Parts' shapes: `n` evenly spaced tabs on each closed shape the operation cuts, in the
/// Part's own coordinates (as `shapes::auto_tabs` does for top-level shapes). True when one was added.
pub fn seed_part_tabs(d: &mut ProjectData, op: OperationId, n: usize) -> bool {
    let mut changed = false;
    for p in &mut d.parts {
        let new: Vec<PartTabPt> = p
            .loops
            .iter()
            .filter(|l| l.uses_operation(op) && l.closed() && l.pt.is_none())
            .flat_map(|l| {
                shapes::auto_tab_points(std::slice::from_ref(l), op, n)
                    .into_iter()
                    .map(move |q| PartTabPt {
                        op,
                        s: l.id,
                        x: q[0],
                        y: q[1],
                    })
            })
            .collect();
        changed |= !new.is_empty();
        p.tabs.extend(new);
    }
    changed
}

/// Removes every manual tab of operation `op` that the Parts hold. True when one was removed.
pub fn clear_part_tabs(d: &mut ProjectData, op: OperationId) -> bool {
    let mut changed = false;
    for p in &mut d.parts {
        let n = p.tabs.len();
        p.tabs.retain(|t| t.op != op);
        changed |= n != p.tabs.len();
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{add_operation, bbox, blank_project, new_circle, new_poly, new_rect};

    fn inst(x: f64, y: f64, rot: f64, mirror: bool) -> PartInstance {
        PartInstance {
            id: 1,
            part: 1,
            x,
            y,
            rot_deg: rot,
            mirror,
            ..PartInstance::default()
        }
    }
    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
    }

    #[test]
    fn to_world_and_to_local_round_trip_at_any_rotation_with_and_without_the_mirror() {
        for rot in [0.0, 30.0, 90.0, 137.5, 180.0, 270.0, 359.0] {
            for mirror in [false, true] {
                let i = inst(12.5, -4.0, rot, mirror);
                for p in [[0.0, 0.0], [10.0, 3.0], [-7.25, 22.0]] {
                    assert!(
                        near(to_local(&i, to_world(&i, p)), p),
                        "rot {rot} mirror {mirror} {p:?}"
                    );
                }
            }
        }
        // mirror first, then turn: (1, 0) mirrored is (-1, 0), turned 90° it is (0, -1)
        let w = to_world(&inst(0.0, 0.0, 90.0, true), [1.0, 0.0]);
        assert!(near(w, [0.0, -1.0]), "{w:?}");
    }

    #[test]
    fn mirroring_a_placement_keeps_one_encoding_and_matches_mirroring_its_points() {
        for rot in [0.0, 45.0, 90.0, 200.0] {
            for mirror in [false, true] {
                for left_right in [true, false] {
                    let a = inst(20.0, 10.0, rot, mirror);
                    let mut b = a.clone();
                    mirror_placement(&mut b, left_right, 50.0);
                    assert!((0.0..360.0).contains(&b.rot_deg));
                    for p in [[3.0, 4.0], [-6.0, 1.5]] {
                        let w = to_world(&a, p);
                        let want = if left_right {
                            [100.0 - w[0], w[1]]
                        } else {
                            [w[0], 100.0 - w[1]]
                        };
                        assert!(
                            near(to_world(&b, p), want),
                            "rot {rot} mirror {mirror} lr {left_right}: {:?} vs {want:?}",
                            to_world(&b, p)
                        );
                    }
                    // twice is the placement it started as
                    mirror_placement(&mut b, left_right, 50.0);
                    assert_eq!(b.mirror, a.mirror);
                    assert!(
                        (b.rot_deg - canonical_rot(a.rot_deg)).abs() < 1e-9
                            && (b.x - a.x).abs() < 1e-9
                            && (b.y - a.y).abs() < 1e-9
                    );
                }
            }
        }
        // a left-to-right flip then a top-to-bottom flip is a half turn: no mirror, rotation + 180
        let mut c = inst(0.0, 0.0, 30.0, false);
        mirror_placement(&mut c, true, 0.0);
        mirror_placement(&mut c, false, 0.0);
        assert!(!c.mirror && (c.rot_deg - 210.0).abs() < 1e-9, "{c:?}");
    }

    #[test]
    fn a_mirrored_instance_reverses_closed_shapes_keeps_open_ones_and_measures_the_start_again() {
        let mut sq = new_poly(
            &[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [0.0, 5.0]],
            true,
            None,
        )
        .unwrap();
        sq.start = Some(0.1);
        let line = new_poly(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], false, None).unwrap();
        let area = |l: &LoopData| crate::clip::area(&l.path());
        let a = area(&sq);
        for (rot, mirror) in [(0.0, false), (90.0, false), (0.0, true), (33.0, true)] {
            let i = inst(50.0, 50.0, rot, mirror);
            let w = shape_world(&i, &sq);
            assert_eq!(
                area(&w).signum(),
                a.signum(),
                "closed shapes keep their winding sense (rot {rot}, mirror {mirror})"
            );
            // the start point is the placed image of the local one
            let want = to_world(&i, shapes::point_at_fraction(&sq, 0.1).unwrap());
            let got = shapes::point_at_fraction(&w, w.start.unwrap()).unwrap();
            assert!(
                (got[0] - want[0]).hypot(got[1] - want[1]) < 2e-3,
                "rot {rot} mirror {mirror}: {got:?} vs {want:?}"
            );
            let wl = shape_world(&i, &line);
            let first = to_world(&i, [0.0, 0.0]);
            assert!(
                ((wl.pts[0] as f64 / S) - first[0]).abs() < 1e-3
                    && ((wl.pts[1] as f64 / S) - first[1]).abs() < 1e-3,
                "open paths keep their order"
            );
        }
    }

    #[test]
    fn rectangles_and_ellipses_survive_only_quarter_turns() {
        let r = new_rect([-5.0, -3.0], [5.0, 3.0], 1.0, None);
        let c = new_circle([0.0, 0.0], 4.0, None);
        assert!(r.rc.is_some() && c.cr.is_some());
        for rot in [0.0, 90.0, 180.0, 270.0] {
            assert!(
                shape_world(&inst(0.0, 0.0, rot, true), &r).rc.is_some(),
                "{rot}"
            );
        }
        assert!(shape_world(&inst(0.0, 0.0, 30.0, false), &r).rc.is_none());
        assert!(
            shape_world(&inst(0.0, 0.0, 30.0, false), &c).cr.is_some(),
            "a circle stays a circle"
        );
    }

    /// Two rectangles in a profile with two manual tabs on the first, and a pocket on the second.
    fn project() -> (ProjectData, BTreeSet<u64>, OperationId, OperationId) {
        let mut d = blank_project().data;
        d.loops
            .push(new_rect([10.0, 10.0], [50.0, 30.0], 0.0, None));
        d.loops
            .push(new_rect([20.0, 15.0], [30.0, 25.0], 0.0, None));
        d.loops.push(new_circle([100.0, 100.0], 3.0, None));
        crate::ids::normalize(&mut d);
        let (a, b) = (d.loops[0].id, d.loops[1].id);
        add_operation(&mut d, &BTreeSet::from([a]), OpKind::Outside);
        let prof = crate::ids::OperationId::from_wire(d.oid).unwrap();
        add_operation(&mut d, &BTreeSet::from([b]), OpKind::Pocket);
        let pocket = crate::ids::OperationId::from_wire(d.oid).unwrap();
        let o = d.ops.iter_mut().find(|o| o.id == prof).unwrap();
        o.p.tabs = true;
        o.p.tab_pts = Some(vec![
            TabPt {
                s: a,
                u: 0.5,
                v: 0.0,
            },
            TabPt {
                s: a,
                u: 1.0,
                v: 0.5,
            },
        ]);
        (d, BTreeSet::from([a, b]), prof, pocket)
    }

    #[test]
    fn make_part_moves_the_shapes_keeps_ids_and_operations_and_converts_the_tabs() {
        let (mut d, sel, prof, pocket) = project();
        let before: Vec<LoopData> = d.loops[..2].to_vec();
        let id = make_part(&mut d, &sel, "").unwrap();
        assert_eq!(d.loops.len(), 1, "the circle stays");
        assert_eq!((d.parts.len(), d.instances.len()), (1, 1));
        let (p, i) = (&d.parts[0], &d.instances[0]);
        assert_eq!(i.id, id);
        assert_eq!(p.name, "Part 1");
        assert_eq!(
            (i.x, i.y),
            (30.0, 20.0),
            "placed at the centre of the shapes"
        );
        assert_eq!(
            p.loops.iter().map(|l| l.id).collect::<BTreeSet<_>>(),
            sel,
            "the shapes keep their ids"
        );
        assert!(p.loops[0].uses_operation(prof) && p.loops[1].uses_operation(pocket));
        assert_eq!(
            bbox(&p.loops[0]).unwrap(),
            [-20.0, -10.0, 20.0, 10.0],
            "local coordinates"
        );
        for (pl, b) in p.loops.iter().zip(&before) {
            assert_eq!(
                shape_world(i, pl).pts,
                b.pts,
                "placed exactly where they were"
            );
        }
        assert_eq!(p.tabs.len(), 2);
        assert!(p.tabs.iter().all(|t| t.op == prof && t.s == before[0].id));
        assert!(
            near([p.tabs[0].x, p.tabs[0].y], [0.0, -10.0])
                && near([p.tabs[1].x, p.tabs[1].y], [20.0, 0.0]),
            "{:?}",
            p.tabs
        );
        assert!(
            d.ops
                .iter()
                .find(|o| o.id == prof)
                .unwrap()
                .p
                .tab_pts
                .as_ref()
                .unwrap()
                .is_empty(),
            "the top-level tabs moved into the Part"
        );
        // ids stay unique across kinds
        let all = crate::ids::all_ids(&d);
        assert_eq!(all.len(), 1 + 1 + 2 + 1);
        assert!(make_part(&mut d, &BTreeSet::new(), "x").is_none());
    }

    #[test]
    fn shape_local_undoes_shape_world_for_every_placement() {
        let l = new_poly(&[[1.0, 2.0], [11.0, 2.0], [6.0, 9.0]], true, None).unwrap();
        for (rot, mirror) in [
            (0.0, false),
            (90.0, false),
            (180.0, true),
            (270.0, true),
            (0.0, true),
        ] {
            let i = inst(40.0, -7.0, rot, mirror);
            let back = shape_local(&i, &shape_world(&i, &l));
            assert_eq!(back.pts, l.pts, "{rot} {mirror}");
        }
    }

    #[test]
    fn moving_turning_deleting_and_picking_instances() {
        let (mut d, sel, _, _) = project();
        let a = make_part(&mut d, &sel, "Box").unwrap();
        let b = duplicate_instance(&mut d, a, 100.0, 0.0).unwrap();
        let both = BTreeSet::from([a, b]);
        assert_eq!(selection_bbox(&d, &both), Some([10.0, 10.0, 150.0, 30.0]));
        let circle = d.loops[0].id;
        let j = selection_bbox(&d, &BTreeSet::from([a, circle])).unwrap();
        assert!(
            near([j[0], j[1]], [10.0, 10.0])
                && near(
                    [(j[2] * 10.0).round() / 10.0, (j[3] * 10.0).round() / 10.0],
                    [103.0, 103.0]
                ),
            "shapes and instances together: {j:?}"
        );
        translate_selection(&mut d, &BTreeSet::from([a, circle]), 5.0, 1.0);
        assert_eq!((d.instances[0].x, d.instances[0].y), (35.0, 21.0));
        assert!((bbox(&d.loops[0]).unwrap()[0] - 102.0).abs() < 0.01);
        d.instances[1].lock = true;
        translate_selection(&mut d, &both, 1.0, 0.0);
        assert_eq!(d.instances[1].x, 130.0, "a locked instance stays");
        d.instances[1].lock = false;
        assert!(rotate_instances(
            &mut d,
            &BTreeSet::from([a]),
            [36.0, 21.0],
            90.0
        ));
        assert_eq!(d.instances[0].rot_deg, 90.0);
        assert!(
            near([d.instances[0].x, d.instances[0].y], [36.0, 21.0]),
            "turned about its own origin"
        );
        assert_eq!(
            pick_instance(&d, [130.0, 10.0], 0.5),
            Some(b),
            "on the outline of the second one"
        );
        assert_eq!(pick_instance(&d, [130.0, 50.0], 0.5), None);
        assert_eq!(
            instances_in_box(&d, [100.0, 0.0, 200.0, 40.0], false),
            vec![b]
        );
        assert_eq!(
            instances_in_box(&d, [0.0, 0.0, 38.0, 40.0], true),
            vec![a],
            "touching"
        );
        assert!(
            set_skip(&mut d, &BTreeSet::from([b]), true)
                && !set_skip(&mut d, &BTreeSet::from([b]), true)
        );
        assert_eq!(
            pick_instance(&d, [130.0, 10.0], 0.5),
            Some(b),
            "a skipped instance is drawn, so picked"
        );
        d.instances[1].hide = true;
        assert_eq!(
            pick_instance(&d, [130.0, 10.0], 0.5),
            None,
            "a hidden one is not"
        );
        assert_eq!(duplicate_instances(&mut d, &both, 0.0, 50.0).len(), 2);
        let all: BTreeSet<u64> = d.instances.iter().map(|i| i.id).collect();
        assert!(delete_instances(&mut d, &all));
        assert!(d.parts.is_empty(), "the Part goes with its last instance");
    }

    #[test]
    fn an_edit_session_writes_back_into_the_part_and_reaches_every_instance() {
        let (mut d, sel, prof, _) = project();
        let a = make_part(&mut d, &sel, "Box").unwrap();
        // the opened instance is turned and mirrored; a sibling sits elsewhere as drawn
        d.instances[0].rot_deg = 90.0;
        d.instances[0].mirror = true;
        let b = duplicate_instance(&mut d, a, 100.0, 50.0).unwrap();
        d.instances[1].rot_deg = 0.0;
        d.instances[1].mirror = false;
        let part0 = d.parts[0].clone();
        let mut s = edit_session(&d, a).unwrap();
        assert!(s.parts.is_empty() && s.instances.is_empty() && s.loops.len() == 2);
        assert_eq!(
            s.ops
                .iter()
                .find(|o| o.id == prof)
                .unwrap()
                .p
                .tab_pts
                .as_ref()
                .unwrap()
                .len(),
            2,
            "the Part's tabs, on the placed shapes"
        );
        // nothing changed: the Part stays as it was
        let mut same = d.clone();
        assert!(commit_session(&mut same, a, &s));
        assert_eq!(
            same.parts[0]
                .loops
                .iter()
                .map(|l| l.pts.clone())
                .collect::<Vec<_>>(),
            part0
                .loops
                .iter()
                .map(|l| l.pts.clone())
                .collect::<Vec<_>>()
        );
        assert_eq!(same.parts[0].tabs.len(), 2);
        for (t, u) in same.parts[0].tabs.iter().zip(&part0.tabs) {
            assert!(near([t.x, t.y], [u.x, u.y]), "{t:?} {u:?}");
        }
        // move the pocket 2 mm up on the stock: in the opened (turned, mirrored) instance's Part that is a move along local x
        let pocket = s.loops[1].id;
        shapes::translate(&mut s.loops[1], 0.0, 2.0);
        s.loops.push(new_circle([0.0, 0.0], 1.0, None));
        let n = crate::ids::fresh(&mut s);
        s.loops.last_mut().unwrap().id = n;
        let g = session_ghosts(&d, a, &s);
        assert_eq!(
            g.len(),
            1 + 3,
            "the circle, and the sibling with its new hole"
        );
        assert!(commit_session(&mut d, a, &s));
        let pl = d.parts[0].loops.iter().find(|l| l.id == pocket).unwrap();
        let b0 = bbox(part0.loops.iter().find(|l| l.id == pocket).unwrap()).unwrap();
        let b1 = bbox(pl).unwrap();
        assert!(
            near([b1[0] - b0[0], b1[1] - b0[1]], [-2.0, 0.0]),
            "{b0:?} {b1:?}"
        );
        assert_eq!(d.parts[0].loops.len(), 3, "the new circle is the Part's");
        assert!(
            crate::ids::all_ids(&d).len()
                == crate::ids::all_ids(&d)
                    .iter()
                    .collect::<BTreeSet<_>>()
                    .len()
        );
        // the sibling sees it too
        let e = crate::expand::cutting(&d);
        assert_eq!(e.loops.len(), 1 + 3 + 3);
        // an emptied Part goes with its instances
        let mut s2 = edit_session(&d, b).unwrap();
        s2.loops.clear();
        assert!(commit_session(&mut d, b, &s2));
        assert!(d.parts.is_empty() && d.instances.is_empty());
    }

    #[test]
    fn duplicate_mirror_copy_and_make_unique() {
        let (mut d, sel, _, _) = project();
        let i0 = make_part(&mut d, &sel, "Side").unwrap();
        let i1 = duplicate_instance(&mut d, i0, 60.0, 0.0).unwrap();
        assert_eq!(d.instances.len(), 2);
        assert_eq!(d.instances[1].x, 90.0);
        let copies = mirror_copy_instances(&mut d, &BTreeSet::from([i1]), true, 10.0);
        assert_eq!(copies.len(), 1);
        let (b1, b2) = (
            part_bbox(&d, &d.instances[1]).unwrap(),
            part_bbox(&d, &d.instances[2]).unwrap(),
        );
        assert!(
            (b2[0] - (b1[2] + 10.0)).abs() < 1e-9 && d.instances[2].mirror,
            "{b1:?} {b2:?}"
        );
        assert!(mirror_instances(&mut d, &BTreeSet::from([i0]), false));
        assert!(d.instances[0].mirror && (d.instances[0].rot_deg - 180.0).abs() < 1e-9);
        // make unique detaches one instance onto a copy of the Part, with fresh ids and its tabs
        let p2 = make_unique(&mut d, &BTreeSet::from([i1])).unwrap();
        assert_eq!(d.parts.len(), 2);
        assert_eq!(d.parts[1].name, "Side (copy)");
        assert_eq!(d.instances.iter().find(|i| i.id == i1).unwrap().part, p2);
        let new_ids: BTreeSet<u64> = d.parts[1].loops.iter().map(|l| l.id).collect();
        assert!(new_ids.is_disjoint(&sel));
        assert!(
            d.parts[1].tabs.iter().all(|t| new_ids.contains(&t.s)) && d.parts[1].tabs.len() == 2
        );
        assert_eq!(
            crate::ids::all_ids(&d).len(),
            1 + 2 + 2 * 2 + 3,
            "every id unique: the circle, two Parts, their shapes, three instances"
        );
    }

    #[test]
    fn break_into_shapes_gives_placed_shapes_their_tabs_and_text_groups() {
        let (mut d, sel, prof, _) = project();
        let spec: crate::model::TextSpec = serde_json::from_str(r#"{"content":"ab","font":"Hack","size":10.0,"spacing":0.0,"align":"Left","path":[[10.0,10.0]]}"#).unwrap();
        d.groups.push(crate::model::ShapeGroup {
            id: 3,
            name: "Text: ab".into(),
            locked: false,
            text: Some(spec),
        });
        d.loops[1].grp = Some(3);
        let i0 = make_part(&mut d, &sel, "").unwrap();
        assert!(
            d.groups.is_empty() && d.parts[0].groups.len() == 1,
            "the text group moved into the Part"
        );
        let i1 = duplicate_instance(&mut d, i0, 0.0, 50.0).unwrap();
        mirror_instances(&mut d, &BTreeSet::from([i1]), true);
        let n = d.loops.len();
        let a = break_into_shapes(&mut d, i0);
        let b = break_into_shapes(&mut d, i1);
        assert_eq!((a.len(), b.len()), (2, 2));
        assert!(
            d.parts.is_empty() && d.instances.is_empty(),
            "the Part goes with its last instance"
        );
        assert_eq!(d.loops.len(), n + 4);
        assert_eq!(crate::ids::all_ids(&d).len(), d.loops.len());
        assert_eq!(
            bbox(&d.loops[n]).unwrap(),
            [10.0, 10.0, 50.0, 30.0],
            "back where it was made"
        );
        let tabs = d
            .ops
            .iter()
            .find(|o| o.id == prof)
            .unwrap()
            .p
            .tab_pts
            .clone()
            .unwrap();
        assert_eq!(tabs.iter().filter(|t| t.s == a[0]).count(), 2);
        assert_eq!(tabs.iter().filter(|t| t.s == b[0]).count(), 2);
        // the unmirrored copy keeps its text, the mirrored one is plain outlines; both groups are new and unlocked
        assert_eq!(d.groups.len(), 2);
        let ga = d.loops.iter().find(|l| l.id == a[1]).unwrap().grp.unwrap();
        let gb = d.loops.iter().find(|l| l.id == b[1]).unwrap().grp.unwrap();
        assert_ne!(ga, gb);
        let (ta, tb) = (
            d.groups.iter().find(|g| g.id == ga).unwrap(),
            d.groups.iter().find(|g| g.id == gb).unwrap(),
        );
        assert!(
            ta.text
                .as_ref()
                .is_some_and(|t| t.path == vec![[10.0, 10.0]])
                && !ta.locked
        );
        assert!(tb.text.is_none());
    }

    #[test]
    fn repair_refs_drops_dangling_instances_tabs_and_orphan_parts() {
        let (mut d, sel, prof, _) = project();
        let i0 = make_part(&mut d, &sel, "").unwrap();
        d.parts.push(PartDef {
            id: 999,
            ..PartDef::default()
        });
        d.instances.push(PartInstance {
            id: 998,
            part: 12345,
            ..PartInstance::default()
        });
        d.ops.retain(|o| o.id != prof);
        let ops: Vec<OperationId> = d.ops.iter().map(|o| o.id).collect();
        repair_refs(&mut d, &ops);
        assert_eq!(
            d.instances.iter().map(|i| i.id).collect::<Vec<_>>(),
            vec![i0]
        );
        assert_eq!(d.parts.len(), 1);
        assert!(d.parts[0].tabs.is_empty() && !d.parts[0].loops[0].uses_operation(prof));
    }

    #[test]
    fn inlays_need_one_placement() {
        let mut d = blank_project().data;
        d.loops
            .push(new_rect([10.0, 10.0], [30.0, 20.0], 0.0, None));
        crate::ids::normalize(&mut d);
        let s = d.loops[0].id;
        add_operation(&mut d, &BTreeSet::from([s]), OpKind::Inlay);
        assert!(inlay_conflicts(&d).is_empty());
        // a one-instance Part is fine
        let i0 = make_part(&mut d, &BTreeSet::from([s]), "Star").unwrap();
        assert!(
            inlay_conflicts(&d).is_empty() && inlay_refused(&d, &BTreeSet::from([s])).is_none()
        );
        let i1 = duplicate_instance(&mut d, i0, 40.0, 0.0).unwrap();
        let c = inlay_conflicts(&d);
        assert_eq!(c.len(), 1);
        assert!(c[0].contains("'Star' (2 instances)"), "{c:?}");
        assert!(inlay_refused(&d, &BTreeSet::from([s])).is_some());
        // a skipped instance is not cut, so one placement is left
        d.instances.iter_mut().find(|i| i.id == i1).unwrap().skip = true;
        assert!(inlay_conflicts(&d).is_empty());
        // a live array of more than one cell is refused
        let mut e = blank_project().data;
        e.loops
            .push(new_rect([10.0, 10.0], [30.0, 20.0], 0.0, None));
        crate::ids::normalize(&mut e);
        let s = e.loops[0].id;
        add_operation(&mut e, &BTreeSet::from([s]), OpKind::Inlay);
        crate::arrays::create(
            &mut e,
            &[0],
            crate::model::GridArray {
                cols: 3,
                rows: 1,
                ..crate::model::GridArray::default()
            },
        );
        let c = inlay_conflicts(&e);
        assert_eq!(
            c.len(),
            1,
            "the pocket; the plug's shapes are not in the array {c:?}"
        );
        assert!(c[0].contains("live array (3 copies)"), "{c:?}");
    }
    #[test]
    fn features_are_picked_attached_tabbed_and_started_on_every_instance() {
        let close = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        let (mut d, sel, prof, pocket) = project();
        let (a, b) = (d.loops[0].id, d.loops[1].id);
        // the outline is 40 x 20 about the Part's origin; the first instance sits at (30, 20) as drawn
        let first = make_part(&mut d, &sel, "Box").unwrap();
        let second = duplicate_instance(&mut d, first, 0.0, 100.0).unwrap();
        // the second is mirrored and turned a quarter: local (x, y) lands at (30 - y, 120 - x)
        {
            let i = d.instances.iter_mut().find(|i| i.id == second).unwrap();
            i.rot_deg = 90.0;
            i.mirror = true;
        }
        let pid = d.parts[0].id;

        // picking: the feature and the instance it was picked on
        assert_eq!(pick_feature(&d, [30.0, 10.0], 0.5), Some((a, first)));
        assert_eq!(pick_feature(&d, [20.0, 120.0], 0.5), Some((a, second)));
        assert_eq!(pick_instance(&d, [20.0, 120.0], 0.5), Some(second));
        assert_eq!(feature_instances(&d, a), Some(2));
        assert_eq!(
            features_in_box(&d, [0.0, 0.0, 60.0, 40.0], false),
            vec![a, b]
        );
        assert_eq!(
            features_in_box(&d, [25.0, 0.0, 26.0, 40.0], true),
            vec![a, b],
            "touching"
        );
        assert_eq!(
            feature_label(&d, &BTreeSet::from([a])).as_deref(),
            Some("Part feature · 2 instances")
        );
        assert_eq!(
            feature_label(&d, &BTreeSet::from([a, b])).as_deref(),
            Some("2 part features · 2 instances")
        );
        assert_eq!(feature_label(&d, &BTreeSet::from([first])), None);

        // attaching and detaching a feature edits the Part, so every instance follows
        assert!(shapes::edit_operation_shapes(
            &mut d,
            &BTreeSet::from([a]),
            pocket,
            shapes::Membership::Add
        ));
        assert!(d.parts[0]
            .loops
            .iter()
            .find(|l| l.id == a)
            .unwrap()
            .uses_operation(pocket));
        assert_eq!(
            crate::expand::cutting(&d)
                .loops
                .iter()
                .filter(|l| l.uses_operation(pocket))
                .count(),
            4
        );
        assert!(shapes::edit_operation_shapes(
            &mut d,
            &BTreeSet::from([a]),
            pocket,
            shapes::Membership::Remove
        ));
        assert_eq!(
            crate::expand::cutting(&d)
                .loops
                .iter()
                .filter(|l| l.uses_operation(pocket))
                .count(),
            2
        );
        // a new operation on a selected instance takes every shape of its Part
        add_operation(&mut d, &BTreeSet::from([second]), OpKind::Online);
        let online = crate::ids::OperationId::from_wire(d.oid).unwrap();
        assert!(d.parts[0].loops.iter().all(|l| l.uses_operation(online)));

        // a tab placed on the second instance is held by the Part and shown on both
        let held = d.parts[0].tabs.len();
        assert_eq!(part_tab_count(&d, prof), held);
        assert!(add_part_tab(&mut d, prof, a, second, [20.0, 125.0]));
        let t = *d.parts[0].tabs.last().unwrap();
        assert!(close([t.x, t.y], [-5.0, 10.0]), "{t:?}");
        let shown: Vec<PlacedTab> = placed_tabs(&d, prof)
            .into_iter()
            .filter(|p| p.index == held)
            .collect();
        assert_eq!(shown.len(), 2);
        assert!(
            shown
                .iter()
                .any(|p| p.instance == first && close(p.at, [25.0, 30.0])),
            "{shown:?}"
        );
        assert!(
            shown
                .iter()
                .any(|p| p.instance == second && close(p.at, [20.0, 125.0])),
            "{shown:?}"
        );
        assert_eq!(
            nearest_feature(&d, prof, [36.0, 31.0]).map(|n| (n.0, n.1)),
            Some((a, first))
        );
        // dragged on the first instance: it moves on both
        assert!(move_part_tab(&mut d, pid, held, a, first, [35.0, 30.5]));
        let t = d.parts[0].tabs[held];
        assert!(close([t.x, t.y], [5.0, 10.0]), "{t:?}");
        assert!(
            !move_part_tab(&mut d, pid, held, a, first, [35.0, 30.5]),
            "no change, no edit"
        );
        // the cut has it on every placement: the expansion turns it into a tab of each placed outline
        let cut = crate::expand::cutting(&d);
        assert_eq!(
            cut.ops
                .iter()
                .find(|o| o.id == prof)
                .unwrap()
                .p
                .tab_pts
                .as_ref()
                .unwrap()
                .len(),
            2 * (held + 1)
        );
        assert!(remove_part_tab(&mut d, pid, held) && !remove_part_tab(&mut d, pid, 99));
        // switching to manual seeds the Part's shapes; back to automatic clears them
        assert!(clear_part_tabs(&mut d, prof));
        assert_eq!(part_tab_count(&d, prof), 0);
        assert!(seed_part_tabs(&mut d, prof, 4));
        assert_eq!(
            part_tab_count(&d, prof),
            4,
            "four on the outline, none on the pocket, which the profile does not cut"
        );

        // the start point, set where the pointer meets the outline on the mirrored, turned instance
        assert!(set_feature_start(&mut d, a, second, [20.0, 125.0]));
        let l = d.parts[0].loops.iter().find(|l| l.id == a).unwrap().clone();
        assert!(close(
            shapes::point_at_fraction(&l, l.start.unwrap()).unwrap(),
            [-5.0, 10.0]
        ));
        for (inst, at) in [(first, [25.0, 30.0]), (second, [20.0, 125.0])] {
            let w = feature_world(&d, a, inst).unwrap();
            assert!(
                close(shapes::point_at_fraction(&w, w.start.unwrap()).unwrap(), at),
                "every instance starts at the same place of its outline"
            );
        }
        assert!(
            !set_feature_start(&mut d, a, second, [20.0, 125.0]),
            "the same place: no change"
        );
        assert!(reset_feature_start(&mut d, a) && !reset_feature_start(&mut d, a));
    }
}
