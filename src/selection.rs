//! What a click or a command on a shape really applies to: a placed text and a user group (Edit > Group) are
//! selected, moved and copied as one unit. Pure functions of the project, so the rules are tested here and the
//! window only calls them.
use crate::model::ProjectData;
use crate::shapes::GroupCopies;
use std::collections::BTreeSet;

/// The shapes of `seed` plus everything that belongs with them: the letters of a placed text and the members of a
/// user group, repeated until nothing more joins (a group can hold a text, and the text's letters can be in a group).
pub fn unit_of(d: &ProjectData, seed: &[usize]) -> Vec<usize> {
    let mut set: BTreeSet<usize> = seed.iter().copied().collect();
    loop {
        let texts: Vec<i64> = set.iter().filter_map(|&i| d.loops.get(i)?.grp).filter(|g| d.groups.iter().any(|x| x.id == *g && x.text.is_some())).collect();
        let ugs: Vec<i64> = set.iter().filter_map(|&i| d.loops.get(i)?.ug).collect();
        let before = set.len();
        for (k, l) in d.loops.iter().enumerate() {
            if l.grp.is_some_and(|g| texts.contains(&g)) || l.ug.is_some_and(|g| ugs.contains(&g)) { set.insert(k); }
        }
        if set.len() == before { break; }
    }
    set.into_iter().collect()
}

/// The selection is exactly one group already, so grouping it again would change nothing.
pub fn is_whole_group(d: &ProjectData, sel: &BTreeSet<usize>) -> bool {
    let ugs: BTreeSet<Option<i64>> = sel.iter().filter_map(|&i| d.loops.get(i)).map(|l| l.ug).collect();
    ugs.len() == 1 && ugs.iter().next().is_some_and(|g| g.is_some())
}

/// Some selected shape is in a user group.
pub fn in_group(d: &ProjectData, sel: &BTreeSet<usize>) -> bool { sel.iter().any(|&i| d.loops.get(i).is_some_and(|l| l.ug.is_some())) }

/// How many separate things the selection holds: a placed text or a group counts once, however many shapes it has.
pub fn unit_count(d: &ProjectData, sel: &BTreeSet<usize>) -> usize {
    let mut left: BTreeSet<usize> = sel.clone();
    let mut n = 0;
    while let Some(&i) = left.iter().next() {
        for k in unit_of(d, &[i]) { left.remove(&k); }
        left.remove(&i);
        n += 1;
    }
    n
}

/// Grouping the selection would do something: two or more units, not already exactly one group.
pub fn can_group(d: &ProjectData, sel: &BTreeSet<usize>) -> bool {
    unit_count(d, sel) >= 2 && !is_whole_group(d, sel)
}

/// Edit > Group. Returns the new selection (the whole unit), or `None` when there was nothing to group.
pub fn group(d: &mut ProjectData, sel: &BTreeSet<usize>) -> Option<BTreeSet<usize>> {
    if !can_group(d, sel) { return None; }
    let all = unit_of(d, &sel.iter().copied().collect::<Vec<_>>());
    let id = GroupCopies::new(&d.loops).fresh();
    for &i in &all { if let Some(l) = d.loops.get_mut(i) { l.ug = Some(id); } }
    Some(all.into_iter().collect())
}

/// Edit > Ungroup: the groups in the selection fall apart. False when nothing was grouped.
pub fn ungroup(d: &mut ProjectData, sel: &BTreeSet<usize>) -> bool {
    if !in_group(d, sel) { return false; }
    for &i in sel { if let Some(l) = d.loops.get_mut(i) { l.ug = None; } }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    fn three_circles() -> ProjectData {
        let mut d = shapes::blank_project().data;
        d.loops.clear();
        for x in [10.0, 30.0, 50.0] { d.loops.push(shapes::new_circle([x, 20.0], 5.0, 0)); }
        d
    }
    fn set(v: &[usize]) -> BTreeSet<usize> { v.iter().copied().collect() }

    #[test]
    fn grouping_needs_two_shapes_and_selects_them_all() {
        let mut d = three_circles();
        assert!(!can_group(&d, &set(&[0])));
        assert_eq!(group(&mut d, &set(&[0, 1])), Some(set(&[0, 1])));
        assert!(d.loops[0].ug.is_some() && d.loops[0].ug == d.loops[1].ug && d.loops[2].ug.is_none());
    }

    #[test]
    fn a_placed_text_is_one_unit_so_it_cannot_be_grouped_alone() {
        let mut d = three_circles();
        // circles 0 and 1 are the letters of one placed text
        let spec: crate::model::TextSpec = serde_json::from_str(r#"{"content":"ab","font":"Hack","size":10.0,"spacing":0.0,"align":"Left"}"#).expect("a text spec");
        d.groups.push(crate::model::ShapeGroup { id: 7, name: "Text".into(), locked: false, text: Some(spec) });
        d.loops[0].grp = Some(7);
        d.loops[1].grp = Some(7);
        assert_eq!(unit_count(&d, &set(&[0, 1])), 1);
        assert!(!can_group(&d, &set(&[0, 1])));
        assert_eq!(unit_count(&d, &set(&[0, 1, 2])), 2);
        assert!(can_group(&d, &set(&[0, 1, 2])));
    }

    #[test]
    fn a_click_on_one_member_reaches_the_whole_group() {
        let mut d = three_circles();
        group(&mut d, &set(&[0, 2]));
        assert_eq!(unit_of(&d, &[2]), vec![0, 2]);
        assert_eq!(unit_of(&d, &[1]), vec![1]);
    }

    #[test]
    fn a_group_that_is_the_whole_selection_is_not_grouped_again() {
        let mut d = three_circles();
        group(&mut d, &set(&[0, 1]));
        assert!(is_whole_group(&d, &set(&[0, 1])));
        assert!(!can_group(&d, &set(&[0, 1])));
        assert_eq!(group(&mut d, &set(&[0, 1])), None);
        // adding a loose shape makes a new group around everything
        assert!(can_group(&d, &set(&[0, 1, 2])));
    }

    #[test]
    fn ungroup_frees_the_selected_members() {
        let mut d = three_circles();
        group(&mut d, &set(&[0, 1, 2]));
        assert!(ungroup(&mut d, &set(&[0, 1, 2])));
        assert!(d.loops.iter().all(|l| l.ug.is_none()));
        assert!(!ungroup(&mut d, &set(&[0, 1, 2])), "nothing left to ungroup");
    }

    #[test]
    fn each_group_gets_its_own_id() {
        let mut d = three_circles();
        group(&mut d, &set(&[0, 1]));
        let first = d.loops[0].ug;
        d.loops.push(shapes::new_circle([70.0, 20.0], 5.0, 0));
        group(&mut d, &set(&[2, 3]));
        assert_ne!(first, d.loops[2].ug);
    }
}

/// The 3×3 reference point (top row first); 6 is the lower-left corner used by older versions.
pub fn anchor_position(b: [f64; 4], anchor: usize) -> [f64; 2] {
    let a = anchor.min(8);
    let (fx, fy) = ((a % 3) as f64 / 2.0, 1.0 - (a / 3) as f64 / 2.0);
    [b[0] + (b[2]-b[0])*fx, b[1] + (b[3]-b[1])*fy]
}

/// Reposition/resize a selection around its chosen reference point.
pub fn bbox_from_anchor(point: [f64; 2], size: [f64; 2], anchor: usize) -> [f64; 4] {
    let origin = anchor_position([0.0,0.0,size[0],size[1]], anchor);
    [point[0]-origin[0], point[1]-origin[1], point[0]-origin[0]+size[0], point[1]-origin[1]+size[1]]
}

/// Selectable units under a point, front to back. Text/user groups occur once and hidden layers are skipped.
pub fn pick_stack(d: &ProjectData, point: [f64; 2], tolerance: f64) -> Vec<usize> {
    let mut seen = BTreeSet::new();
    let mut hits = Vec::new();
    for (i,l) in d.loops.iter().enumerate().rev() {
        if d.shape_hidden(l) || seen.contains(&i) { continue; }
        if crate::shapes::dist_to_loop(l,point) <= tolerance || crate::shapes::point_in_loop(l,point) {
            seen.extend(unit_of(d,&[i]));
            hits.push(i);
        }
    }
    hits
}

#[cfg(test)]
mod precision_tests {
    use super::*;
    #[test]
    fn all_nine_anchors_stay_fixed_when_resizing() {
        let original = [10.0,20.0,50.0,40.0];
        for anchor in 0..9 {
            let point = anchor_position(original,anchor);
            let resized = bbox_from_anchor(point,[80.0,60.0],anchor);
            assert_eq!(anchor_position(resized,anchor),point);
            assert_eq!([resized[2]-resized[0],resized[3]-resized[1]],[80.0,60.0]);
        }
        assert_eq!(anchor_position(original,6),[10.0,20.0]);
        assert_eq!(bbox_from_anchor([30.0,30.0],[80.0,60.0],4),[-10.0,0.0,70.0,60.0]);
    }
    #[test]
    fn overlapping_stack_skips_hidden_shapes_and_groups() {
        let mut d = crate::shapes::blank_project().data;
        d.loops = (0..4).map(|_| crate::shapes::new_circle([20.0,20.0],10.0,0)).collect();
        d.loops[0].ug=Some(1); d.loops[1].ug=Some(1);
        assert_eq!(pick_stack(&d,[20.0,20.0],1.0),vec![3,2,1]);
        let layer=d.add_layer("hidden"); d.layer_mut(layer).unwrap().hidden=true; d.loops[3].lay=Some(layer);
        assert_eq!(pick_stack(&d,[20.0,20.0],1.0),vec![2,1]);
        assert!(pick_stack(&d,[200.0,200.0],1.0).is_empty());
    }
}
