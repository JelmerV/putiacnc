//! Grid arrays: copies of shapes in columns and rows, each copy in the same operations as its original (Array and copy → Grid,
//! like LightBurn's Grid Array, with its spacing, row and column shift, mirror and direction options).
//!
//! A live array ("virtual array", `ProjectData::arrays`) keeps only its originals in the drawing: the shapes whose `arr` is the
//! array's id. The copies are made from them whenever they are needed, so a change to an original reaches every copy. [`expand`]
//! is the project as it is cut (the generator, the warnings and the setup sheet go through it, so the G-code, the 3D preview and
//! the checks all have the copies), [`copies`] is what the drawing shows faded, and [`flatten`] turns the copies into shapes of
//! their own.
use crate::model::{GridArray, LoopData, ProjectData, TabPt};
use crate::shapes;
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};


/// Most cells one array makes, the originals' included (a guard against a file that asks for millions).
pub const MAX_CELLS: usize = 10_000;

/// Where one cell of a grid goes: its column and row, how far it moves from the originals (mm), and whether its shapes are mirrored
/// left to right (`flip_x`) or top to bottom (`flip_y`) about the centre of the originals first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cell { pub col: u32, pub row: u32, pub dx: f64, pub dy: f64, pub flip_x: bool, pub flip_y: bool }

impl GridArray {
    /// The distance from one column to the next and from one row to the next, for originals whose bounding box is `b`.
    pub fn pitch(&self, b: [f64; 4]) -> (f64, f64) {
        let f = |v: f64| if v.is_finite() { v } else { 0.0 };
        if self.centres { (f(self.sx), f(self.sy)) } else { (b[2] - b[0] + f(self.sx), b[3] - b[1] + f(self.sy)) }
    }
    /// How many cells the grid has, the originals' included.
    pub fn cell_count(&self) -> usize { (self.cols.max(1) as usize).saturating_mul(self.rows.max(1) as usize).min(MAX_CELLS) }
}

/// Every cell of the grid but the first (where the originals are), row by row from the originals' row.
/// Odd rows move `row_shift` along X and odd columns `col_shift` along Y; the mirror options flip odd columns or rows (a cell that is in an
/// odd column and an odd row, both mirrored the same way, is flipped twice: not at all).
pub fn cells(g: &GridArray, b: [f64; 4]) -> Vec<Cell> {
    let (px, py) = g.pitch(b);
    let fin = |v: f64| if v.is_finite() { v } else { 0.0 };
    let (sx, sy) = (if g.rev_x { -1.0 } else { 1.0 }, if g.rev_y { -1.0 } else { 1.0 });
    let mut v = Vec::with_capacity(g.cell_count().saturating_sub(1));
    'rows: for r in 0..g.rows.max(1) {
        for c in 0..g.cols.max(1) {
            if r == 0 && c == 0 { continue; }
            if v.len() + 1 >= MAX_CELLS { break 'rows; }
            let (odd_c, odd_r) = (c % 2 == 1, r % 2 == 1);
            v.push(Cell {
                col: c, row: r,
                dx: sx * c as f64 * px + if odd_r { fin(g.row_shift) } else { 0.0 },
                dy: sy * r as f64 * py + if odd_c { fin(g.col_shift) } else { 0.0 },
                flip_x: (odd_c && g.mir_col_x) != (odd_r && g.mir_row_x),
                flip_y: (odd_c && g.mir_col_y) != (odd_r && g.mir_row_y),
            });
        }
    }
    v
}

/// One copy of one original of a live array.
#[derive(Debug, Clone)]
pub struct Copy {
    pub array: i64,
    /// The original's id in the project's shapes.
    pub src: u64,
    pub cell: Cell,
    pub shape: LoopData,
}

/// The ids of the originals of live array `id`.
pub fn originals(d: &ProjectData, id: i64) -> Vec<u64> {
    d.loops.iter().filter(|l| l.arr == Some(id)).map(|l| l.id).collect()
}

/// The live array the shapes `sel` belong to (the first one, when they belong to several).
pub fn array_of<'a>(d: &'a ProjectData, sel: impl IntoIterator<Item = &'a u64>) -> Option<&'a GridArray> {
    if d.arrays.is_empty() { return None; }
    let by_id: HashMap<u64, &LoopData> = d.loops.iter().map(|l| (l.id, l)).collect();
    sel.into_iter().filter_map(|id| by_id.get(id)?.arr).find_map(|id| d.arrays.iter().find(|g| g.id == id))
}

/// Shapes laid out as the grid `g` would place copies of the shapes whose ids are in `src`: one shape per original per cell, cell by
/// cell. The copies keep everything of their original (operations, layer, groups) but the live array.
pub fn place(loops: &[LoopData], src: &[u64], g: &GridArray) -> Vec<Copy> {
    let by_id: HashMap<u64, &LoopData> = loops.iter().map(|l| (l.id, l)).collect();
    let bases: Vec<(u64, &LoopData)> = src.iter().filter_map(|&id| by_id.get(&id).map(|&l| (id, l))).collect();
    let Some(b) = shapes::bbox_many(bases.iter().map(|(_, l)| *l)) else { return vec![] };
    let c = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let mut out = Vec::new();
    for cell in cells(g, b) {
        for &(id, base) in &bases {
            let mut l = base.clone();
            l.arr = None;
            if cell.flip_x { shapes::mirror_x(&mut l, c[0]); }
            if cell.flip_y { shapes::mirror_y(&mut l, c[1]); }
            shapes::translate(&mut l, cell.dx, cell.dy);
            out.push(Copy { array: g.id, src: id, cell, shape: l });
        }
    }
    out
}

/// The copies of one live array.
pub fn copies_of(d: &ProjectData, g: &GridArray) -> Vec<Copy> { place(&d.loops, &originals(d, g.id), g) }

/// The copies of every live array.
pub fn copies(d: &ProjectData) -> Vec<Copy> { d.arrays.iter().flat_map(|g| copies_of(d, g)).collect() }

/// The id a copy gets in an expanded project: the top bit is `ids::EXPANDED_ID`'s, so a synthetic copy can never be taken for a
/// drawn shape, and the rest is derived from where the copy came from, so the same project expands to the same ids.
pub fn expanded_id(arr: i64, col: u32, row: u32, src: u64) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for part in [0, arr as u64, col as u64, row as u64, src] {
        for b in part.to_le_bytes() { h ^= b as u64; h = h.wrapping_mul(0x0000_0100_0000_01b3); }
    }
    crate::ids::EXPANDED_ID | (h & (crate::ids::EXPANDED_ID - 1))
}

/// Adds one copy under `id`, with the manual tabs of its original (mirrored with it, as a tab is anchored to a spot in its shape's
/// bounding box so a mirrored copy has it on the other side).
fn add_copy(d: &mut ProjectData, mut cp: Copy, id: u64) {
    for o in d.ops.iter_mut() {
        let Some(v) = o.p.tab_pts.as_mut() else { continue };
        let extra: Vec<TabPt> = v.iter().filter(|t| t.s == cp.src)
            .map(|t| TabPt { s: id, u: if cp.cell.flip_x { 1.0 - t.u } else { t.u }, v: if cp.cell.flip_y { 1.0 - t.v } else { t.v } }).collect();
        v.extend(extra);
    }
    cp.shape.id = id;
    d.loops.push(cp.shape);
}

/// Adds `copies` to the project's shapes as shapes of their own (fresh ids, `ids::fresh`), with the manual tabs of their originals
/// (mirrored with them), and returns their new ids.
pub fn push_copies(d: &mut ProjectData, copies: Vec<Copy>) -> Vec<u64> {
    let mut ids = Vec::with_capacity(copies.len());
    for cp in copies {
        let id = crate::ids::fresh(d);
        add_copy(d, cp, id);
        ids.push(id);
    }
    ids
}

/// The project as it is cut: the copies of every live array added as ordinary shapes after the drawing's own (whose indices stay the
/// same), and no live arrays left. The project itself when it has none, so expanding twice is the same as once.
pub fn expand(d: &ProjectData) -> Cow<'_, ProjectData> {
    if d.arrays.is_empty() && !d.loops.iter().any(|l| l.arr.is_some()) { return Cow::Borrowed(d); }
    let mut e = d.clone();
    for cp in copies(d) {
        let id = expanded_id(cp.array, cp.cell.col, cp.cell.row, cp.src);
        add_copy(&mut e, cp, id);
    }
    for l in e.loops.iter_mut() { l.arr = None; }
    e.arrays.clear();
    Cow::Owned(e)
}

/// Where the holding tabs of operation `op` (its index) sit in the drawing, the copies of live arrays included: each tab's point on its
/// outline and the outline's direction there, `None` for one that has no outline to sit on. Manual tabs come first in the order of the
/// operation's own list (so an index into that list is an index here), then those of the copies. Automatic tabs sit at `marks`, where
/// the generated toolpath left them, or at evenly spaced estimates when there is none; each is put on the nearest outline of the
/// operation in the expanded project, so a copy's tab stays on the copy rather than being pulled onto its original.
pub fn tab_spots(d: &ProjectData, op: usize, marks: Option<&[[f64; 2]]>) -> Vec<Option<([f64; 2], [f64; 2])>> {
    let e = expand(d);
    let Some(o) = e.ops.get(op) else { return vec![] };
    if let Some(v) = o.p.tab_pts.as_ref() { return v.iter().map(|t| shapes::tab_resolve(&e.loops, o.id, t)).collect(); }
    let spots = match marks {
        Some(m) => m.to_vec(),
        None => shapes::auto_tab_points(&e.loops, o.id, o.p.tab_n.unwrap_or(4.0).round().max(1.0) as usize),
    };
    let outlines: Vec<&LoopData> = e.loops.iter().filter(|l| l.uses_operation(o.id)).collect();
    spots.into_iter().map(|t| {
        outlines.iter().filter_map(|l| shapes::nearest_on_loop(l, t)).min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| (n.0, n.2))
    }).collect()
}

/// Makes the shapes `src` the originals of a new live array laid out as `g` (its id is chosen here) and returns the id. A shape that was
/// an original of another array leaves it.
pub fn create(d: &mut ProjectData, src: &[usize], mut g: GridArray) -> i64 {
    let id = d.arrays.iter().map(|a| a.id).max().unwrap_or(0) + 1;
    g.id = id;
    for &i in src { if let Some(l) = d.loops.get_mut(i) { l.arr = Some(id); } }
    d.arrays.push(g);
    prune(d);
    id
}

/// Ends live array `id`: its originals stay as ordinary shapes and its copies go.
pub fn remove(d: &mut ProjectData, id: i64) {
    for l in d.loops.iter_mut().filter(|l| l.arr == Some(id)) { l.arr = None; }
    d.arrays.retain(|g| g.id != id);
}

/// Turns the copies of live array `id` into shapes of their own and ends the array; returns the new shapes' ids. Each cell's copy of
/// a group is a group of its own, and a copy of a placed text a text of its own (as Duplicate makes them).
pub fn flatten(d: &mut ProjectData, id: i64) -> Vec<u64> {
    let Some(g) = d.arrays.iter().find(|g| g.id == id).cloned() else { return vec![] };
    let mut cps = copies_of(d, &g);
    let mut gc = shapes::GroupCopies::new(&d.loops);
    let mut texts: HashMap<i64, Option<i64>> = HashMap::new();
    let mut at = None;
    for cp in cps.iter_mut() {
        if at != Some((cp.cell.col, cp.cell.row)) { gc.next_batch(); texts.clear(); at = Some((cp.cell.col, cp.cell.row)); }
        gc.apply(&mut cp.shape);
        cp.shape.grp = cp.shape.grp.and_then(|k| *texts.entry(k).or_insert_with(|| shapes::copy_text_group(d, k)));
    }
    let r = push_copies(d, cps);
    remove(d, id);
    r
}

/// Forgets the live arrays none of whose originals are left (they were all deleted), and the links of shapes to arrays that are gone.
pub fn prune(d: &mut ProjectData) {
    let used: BTreeSet<i64> = d.loops.iter().filter_map(|l| l.arr).collect();
    d.arrays.retain(|g| used.contains(&g.id));
    let ids: BTreeSet<i64> = d.arrays.iter().map(|g| g.id).collect();
    for l in d.loops.iter_mut() { if l.arr.is_some_and(|a| !ids.contains(&a)) { l.arr = None; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Units;
    use crate::shapes::{add_operation, blank_project, new_rect};

    fn grid(cols: u32, rows: u32) -> GridArray { GridArray { cols, rows, sx: 5.0, sy: 2.0, ..GridArray::default() } }
    fn centre(l: &LoopData) -> [f64; 2] { let b = shapes::bbox(l).unwrap(); [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0] }
    fn near(a: [f64; 2], b: [f64; 2]) -> bool { (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3 }

    /// A 10 x 4 rectangle at (10, 10) in a profile operation.
    fn project() -> ProjectData {
        let mut f = blank_project();
        f.data.loops.push(new_rect([10.0, 10.0], [20.0, 14.0], 0.0, 0));
        crate::ids::normalize(&mut f.data);
        let sel: BTreeSet<u64> = [f.data.loops[0].id].into_iter().collect();
        assert!(add_operation(&mut f.data, &sel, crate::opkind::OpKind::Outside).is_some());
        f.data
    }

    #[test]
    fn edge_gap_and_centre_spacing() {
        let b = [0.0, 0.0, 10.0, 4.0];
        let c = cells(&grid(3, 2), b);
        assert_eq!(c.len(), 5);
        assert!(near([c[1].dx, c[1].dy], [30.0, 0.0]), "{:?}", c[1]);
        assert!(near([c[2].dx, c[2].dy], [0.0, 6.0]), "{:?}", c[2]);
        let c = cells(&GridArray { centres: true, sx: 12.0, sy: 7.0, ..grid(2, 2) }, b);
        assert!(near([c[0].dx, c[0].dy], [12.0, 0.0]) && near([c[2].dx, c[2].dy], [12.0, 7.0]), "{c:?}");
    }

    #[test]
    fn row_shift_moves_every_other_row_and_column_shift_every_other_column() {
        let c = cells(&GridArray { row_shift: 7.5, col_shift: -1.0, ..grid(2, 3) }, [0.0, 0.0, 10.0, 4.0]);
        let at = |col, row| c.iter().find(|k| k.col == col && k.row == row).map(|k| [k.dx, k.dy]).unwrap();
        assert!(near(at(1, 0), [15.0, -1.0]));
        assert!(near(at(0, 1), [7.5, 6.0]));
        assert!(near(at(1, 1), [22.5, 5.0]));
        assert!(near(at(0, 2), [0.0, 12.0]), "row 2 is not shifted");
    }

    #[test]
    fn mirror_and_reverse() {
        let g = GridArray { mir_col_x: true, mir_row_x: true, mir_row_y: true, rev_x: true, rev_y: true, ..grid(2, 2) };
        let c = cells(&g, [0.0, 0.0, 10.0, 4.0]);
        assert!(c[0].dx < 0.0 && c[1].dy < 0.0, "the grid grows left and down: {c:?}");
        assert!(c[0].flip_x && !c[0].flip_y);
        assert!(c[1].flip_x && c[1].flip_y, "an odd row: {:?}", c[1]);
        assert!(!c[2].flip_x && c[2].flip_y, "odd column and odd row both flip left to right: none");
    }

    #[test]
    fn a_huge_grid_is_capped() {
        assert_eq!(cells(&grid(100_000, 100_000), [0.0, 0.0, 1.0, 1.0]).len(), MAX_CELLS - 1);
    }

    #[test]
    fn live_copies_are_cut_with_the_operation_and_follow_the_original() {
        let mut d = project();
        let id = create(&mut d, &[0], GridArray { sx: 10.0, sy: 10.0, ..grid(3, 2) });
        assert_eq!(d.loops[0].arr, Some(id));
        let e = expand(&d);
        assert_eq!(e.loops.len(), 6);
        assert!(e.arrays.is_empty() && e.loops.iter().all(|l| l.arr.is_none() && l.uses_operation(d.ops[0].id)));
        assert!(near(centre(&e.loops[5]), [15.0 + 40.0, 12.0 + 14.0]));
        // the G-code cuts all six
        let one = crate::generate(&{ let mut x = d.clone(); remove(&mut x, id); x }, Units::Metric).unwrap();
        let six = crate::generate(&d, Units::Metric).unwrap();
        assert!((six.cut_len_mm - 6.0 * one.cut_len_mm).abs() < 1e-3 * six.cut_len_mm, "{} vs {}", six.cut_len_mm, one.cut_len_mm);
        // moving the original moves every copy
        shapes::translate(&mut d.loops[0], 100.0, 0.0);
        assert!(near(centre(&expand(&d).loops[5]), [155.0, 26.0]));
        // and expanding again changes nothing
        let e = expand(&d).into_owned();
        assert!(matches!(expand(&e), Cow::Borrowed(_)));
    }

    #[test]
    fn manual_tabs_go_with_the_copies_and_mirror_with_them() {
        let mut d = project();
        let src = d.loops[0].id;
        d.ops[0].p.tabs = true;
        d.ops[0].p.tab_pts = Some(vec![TabPt { s: src, u: 0.25, v: 0.0 }]);
        create(&mut d, &[0], GridArray { mir_col_x: true, ..grid(2, 1) });
        let e = expand(&d);
        let t = e.ops[0].p.tab_pts.as_ref().unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!((t[1].u, t[1].v), (0.75, 0.0));
        assert_eq!(t[1].s, e.loops[1].id, "the copied tab is anchored to the copy");
        assert!(shapes::tab_resolve(&e.loops, e.ops[0].id, &t[1]).is_some());
    }

    #[test]
    fn automatic_tabs_stay_on_the_copy_they_belong_to() {
        let mut d = project();
        d.ops[0].p.tabs = true;
        d.ops[0].p.tab_n = Some(2.0);
        create(&mut d, &[0], GridArray { sx: 30.0, ..grid(3, 1) });
        let e = expand(&d);
        let boxes: Vec<[f64; 4]> = e.loops.iter().map(|l| shapes::bbox(l).unwrap()).collect();
        let inside = |p: [f64; 2]| boxes.iter().position(|b| p[0] >= b[0] - 1e-6 && p[0] <= b[2] + 1e-6 && p[1] >= b[1] - 1e-6 && p[1] <= b[3] + 1e-6);
        let count = |spots: &[Option<([f64; 2], [f64; 2])>]| {
            let mut n = vec![0; boxes.len()];
            for s in spots { n[inside(s.unwrap().0).expect("a tab on an outline")] += 1; }
            n
        };
        // where the generated toolpath leaves them: the marks of the copies stay on the copies
        let out = crate::generate(&d, Units::Metric).unwrap();
        let marks: Vec<[f64; 2]> = out.tab_marks.iter().filter(|m| m.op == 0).map(|m| m.mid).collect();
        assert_eq!(marks.len(), 6, "two tabs on each of three outlines");
        assert_eq!(count(&tab_spots(&d, 0, Some(&marks))), vec![2, 2, 2]);
        // the estimate made while the toolpath is out of date
        assert_eq!(count(&tab_spots(&d, 0, None)), vec![2, 2, 2]);
        // manual tabs: the original's first, in its own list's order, then the copies'
        d.ops[0].p.tab_pts = Some(vec![TabPt { s: d.loops[0].id, u: 0.5, v: 0.0 }]);
        let m = tab_spots(&d, 0, None);
        assert_eq!(count(&m), vec![1, 1, 1]);
        assert_eq!(inside(m[0].unwrap().0), Some(0));
    }

    #[test]
    fn flatten_makes_real_shapes_and_remove_drops_the_copies() {
        let mut d = project();
        d.loops[0].ug = Some(4);
        let id = create(&mut d, &[0], grid(2, 2));
        let mut f = d.clone();
        let r = flatten(&mut f, id);
        assert_eq!(r.len(), 3);
        assert_eq!(r, f.loops[1..].iter().map(|l| l.id).collect::<Vec<_>>(), "the new shapes' ids are real, fresh ids");
        assert!(r.iter().all(|&id| id > 0 && id < crate::ids::EXPANDED_ID));
        assert!(f.arrays.is_empty() && f.loops.iter().all(|l| l.arr.is_none()));
        assert_eq!(expand(&f).loops.len(), 4);
        let groups: BTreeSet<i64> = f.loops.iter().filter_map(|l| l.ug).collect();
        assert_eq!(groups.len(), 4, "each copy of a group is a group of its own");
        remove(&mut d, id);
        assert!(d.arrays.is_empty() && d.loops.len() == 1 && d.loops[0].arr.is_none());
    }

    #[test]
    fn an_array_whose_originals_are_gone_is_forgotten() {
        let mut d = project();
        let id = create(&mut d, &[0], grid(2, 1));
        d.loops.clear();
        prune(&mut d);
        assert!(d.arrays.is_empty());
        d.loops.push(LoopData { arr: Some(id), ..new_rect([0.0, 0.0], [1.0, 1.0], 0.0, 0) });
        prune(&mut d);
        assert!(d.loops[0].arr.is_none());
    }

    #[test]
    fn a_live_array_round_trips_through_the_file() {
        let mut f = blank_project();
        f.data = project();
        create(&mut f.data, &[0], GridArray { row_shift: 3.0, mir_row_y: true, ..grid(4, 3) });
        let json = serde_json::to_string(&f).unwrap();
        assert!(json.contains("\"rowShift\":3.0") && json.contains("\"arr\":1"), "{json}");
        let back = crate::load_project(&json).unwrap();
        assert_eq!(back.data.arrays, f.data.arrays);
        assert_eq!(expand(&back.data).loops.len(), 12);
    }
}
