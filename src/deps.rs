//! What deleting shapes does to the operations that cut them, so the window can say so before it happens: "Pocket loses 2 of its 3
//! shapes", "Profile outside loses its only shape". Detaching the shapes from one operation instead keeps them for the others.
use crate::model::ProjectData;
use std::collections::BTreeSet;

/// One operation that uses some of the shapes about to be deleted.
#[derive(Debug, Clone, PartialEq)]
pub struct Impact {
    pub op: i64,
    /// Its name as the Operations panel shows it.
    pub name: String,
    /// How many of its objects (a placed text or a group counts once) are among the shapes, and how many it has in all.
    pub losing: usize,
    pub total: usize,
}

impl Impact {
    /// It would be left with nothing to cut.
    pub fn emptied(&self) -> bool { self.losing >= self.total }
    /// The sentence the question shows.
    pub fn text(&self) -> String {
        use crate::i18n::{tr_f, tr_nf};
        if self.emptied() {
            if self.total == 1 { tr_f("{op} loses its only shape and will have nothing to cut", &[("op", &self.name)]) }
            else { tr_f("{op} loses all {n} of its shapes and will have nothing to cut", &[("op", &self.name), ("n", &self.total)]) }
        } else { tr_nf(self.total as u64, "{op} loses {k} of its {n} shape", "{op} loses {k} of its {n} shapes", &[("op", &self.name), ("k", &self.losing), ("n", &self.total)]) }
    }
}

/// The operations that would lose shapes if `sel` were deleted, in the order of the operation list.
pub fn impact(d: &ProjectData, sel: &BTreeSet<u64>) -> Vec<Impact> {
    d.ops.iter().filter_map(|o| {
        let total = ProjectData::object_count(d.loops.iter().filter(|l| l.uses_operation(o.id)));
        let losing = ProjectData::object_count(d.loops.iter().filter(|l| sel.contains(&l.id)).filter(|l| l.uses_operation(o.id)));
        (losing > 0).then(|| Impact { op: o.id, name: crate::objects::operation_name(o), losing, total })
    }).collect()
}

/// Takes the shapes of `sel` out of operation `op` only: the shapes stay, and so do the other operations' links to them. True when
/// something changed.
pub fn detach(d: &mut ProjectData, sel: &BTreeSet<u64>, op: i64) -> bool {
    let positions: BTreeSet<usize> = crate::ids::positions(d, sel).into_iter().collect();
    crate::shapes::edit_operation_shapes(d, &positions, op, crate::shapes::Membership::Remove)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    #[test]
    fn deleting_names_the_operations_that_lose_shapes_and_detaching_spares_the_rest() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0), shapes::new_circle([90.0, 10.0], 2.0, 0)];
        crate::ids::normalize(&mut d);
        let ids: Vec<u64> = d.loops.iter().map(|l| l.id).collect();
        shapes::add_operation(&mut d, &[0].into_iter().collect(), "outside");
        let profile = d.act;
        shapes::add_operation(&mut d, &[1, 2].into_iter().collect(), "drill");
        let drill = d.act;
        // the first circle is shared with the profile too
        shapes::edit_operation_shapes(&mut d, &[1].into_iter().collect(), profile, shapes::Membership::Add);
        let sel: BTreeSet<u64> = [ids[1]].into_iter().collect();
        let im = impact(&d, &sel);
        assert_eq!(im.iter().map(|i| (i.op, i.losing, i.total)).collect::<Vec<_>>(), vec![(profile, 1, 2), (drill, 1, 2)]);
        assert_eq!(im[1].text(), "Drill loses 1 of its 2 shapes");
        assert!(impact(&d, &[ids[0], ids[1]].into_iter().collect())[0].emptied());
        assert_eq!(impact(&d, &[ids[0], ids[1]].into_iter().collect())[0].text(), "Profile outside loses all 2 of its shapes and will have nothing to cut");
        // detach from the profile only: the circle stays, still drilled
        assert!(detach(&mut d, &sel, profile));
        assert_eq!(d.loops.len(), 3);
        assert!(d.loops[1].uses_operation(drill) && !d.loops[1].uses_operation(profile));
        assert_eq!(impact(&d, &sel).len(), 1);
        assert!(impact(&d, &[ids[0]].into_iter().collect())[0].text().contains("its only shape"));
        assert!(impact(&d, &BTreeSet::new()).is_empty());
    }
}
