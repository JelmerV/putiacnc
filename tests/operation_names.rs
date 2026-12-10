//! Operation labels are optional metadata and do not change machining behavior.
use patiocnc_core::{generate, load_project, save_project, Units};
#[test]
fn names_round_trip_and_old_files_keep_their_toolpaths() {
    let mut project = load_project(include_str!("data/two_ops_toolchange.project.json")).unwrap();
    assert!(project.data.ops.iter().all(|o| o.name.is_empty()));
    let before = generate(&project.data, Units::Metric).unwrap();
    project.data.ops[0].name = "Rough pocket".into();
    project.data.ops[1].name = "Finish outside".into();
    let restored = load_project(&save_project(&project).unwrap()).unwrap();
    assert_eq!(restored.data.ops[0].name, "Rough pocket");
    assert_eq!(restored.data.ops[1].name, "Finish outside");
    assert_eq!(
        generate(&restored.data, Units::Metric).unwrap().lines,
        before.lines
    );
}
