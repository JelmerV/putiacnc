//! In-place duplication keeps editable copies without cancelling even-odd toolpath regions.
use patiocnc_core::{generate, load_project, Units};

#[test]
fn coincident_copies_keep_the_original_toolpath_and_holes() {
    for text in [
        include_str!("data/two_ops_toolchange.project.json"),
        include_str!("data/outside_holes.project.json"),
        include_str!("data/pocket_island.project.json"),
    ] {
        let mut project = load_project(text).unwrap();
        let original = generate(&project.data, Units::Metric).unwrap();
        let originals = project.data.loops.clone();
        for _ in 0..2 {
            project.data.loops.extend(originals.clone());
            let copied = generate(&project.data, Units::Metric).unwrap();
            assert_eq!(
                copied.lines, original.lines,
                "coincident copies must not remove contours, fill holes or add repeated cuts"
            );
        }
        assert_eq!(
            project.data.loops.len(),
            originals.len() * 3,
            "generation must leave editable geometry intact"
        );
    }
}
