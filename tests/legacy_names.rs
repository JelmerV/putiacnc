//! Files PutiaCNC wrote open in PatioCNC, translated in one step at load (rebrand decision D2, `src/legacy.rs`, rows L-PUTIA-xx of
//! `docs/legacy.md`), and nothing PatioCNC writes carries an old name. The fixtures are in `tests/fixtures/putiacnc/`.
use patiocnc_core::backup::Manifest;
use patiocnc_core::toollib::ToolLibs;
use patiocnc_core::{load_project, save_project};
use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn read(rel: &str) -> String {
    std::fs::read_to_string(root().join(rel)).unwrap()
}

/// L-PUTIA-01: a `.putia` project with `"app": "putia-cnc"` loads as its PatioCNC twin and saves with the current tag only.
#[test]
fn a_putiacnc_project_loads_as_its_patiocnc_twin() {
    let old = read("tests/fixtures/putiacnc/two_ops_toolchange.putia");
    assert!(
        old.contains(r#""app":"putia-cnc""#),
        "the fixture must stay in the old format"
    );
    let twin = load_project(&read("tests/data/two_ops_toolchange.project.json")).unwrap();
    let p = load_project(&old).unwrap();
    assert_eq!(p.app, "patio-cnc");
    assert_eq!(save_project(&p).unwrap(), save_project(&twin).unwrap());
    assert!(!save_project(&p).unwrap().contains("putia"));
}

/// A file of another program is still refused, by name.
#[test]
fn another_programs_file_is_still_refused() {
    let other = read("tests/data/two_ops_toolchange.project.json")
        .replace(r#""app":"patio-cnc""#, r#""app":"other-cam""#);
    assert_eq!(
        load_project(&other).unwrap_err(),
        "This is not a PatioCNC project file."
    );
}

/// L-PUTIA-01 through the command line: the same G-code, byte for byte, from the `.putia` file and from its twin.
#[test]
fn patio_gcode_writes_the_same_program_from_a_putia_file() {
    let dir = std::env::temp_dir().join(format!("patio-legacy-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let run = |input: PathBuf, out: &str| {
        let o = Command::new(env!("CARGO_BIN_EXE_patio-gcode"))
            .arg(&input)
            .arg("-o")
            .arg(dir.join(out))
            .env("PATIOCNC_CONFIG_DIR", dir.join("cfg"))
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        std::fs::read(dir.join(out)).unwrap()
    };
    let old = run(
        root().join("tests/fixtures/putiacnc/two_ops_toolchange.putia"),
        "old.nc",
    );
    let new = run(
        root().join("tests/data/two_ops_toolchange.project.json"),
        "new.nc",
    );
    assert_eq!(old, new);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// L-PUTIA-03: a library exported by PutiaCNC imports; L-PUTIA-04: PutiaCNC's store is read and written back with the new tag.
#[test]
fn putiacnc_tool_libraries_import() {
    let mut libs = ToolLibs::from_json(r#"{"app":"putia-cnc-toollibs","v":1,"cur":"l","libs":[{"id":"l","name":"Mine","tools":[]}]}"#).unwrap();
    assert!(libs.to_json().contains(r#""app": "patio-cnc-toollibs""#));
    let (name, n) = libs
        .import(&read("tests/fixtures/putiacnc/tools.json"))
        .unwrap();
    assert_eq!((name.as_str(), n), ("PutiaCNC export", 2));
    assert!(!libs.to_json().contains("putia-cnc"));
    assert!(libs
        .import(r#"{"app":"other-tools","v":1,"tools":[{"dia":3}]}"#)
        .is_err());
}

/// L-PUTIA-06: a PutiaCNC setup backup's manifest is accepted.
#[test]
fn a_putiacnc_setup_backup_manifest_is_accepted() {
    let m = Manifest::parse(r#"{"app":"putiacnc-setup","v":1,"created":0,"app_version":"0.8.0"}"#)
        .unwrap();
    assert_eq!(m.v, 1);
    assert!(
        Manifest::parse(r#"{"app":"other-setup","v":1,"created":0,"app_version":"0.8.0"}"#)
            .is_err()
    );
}
