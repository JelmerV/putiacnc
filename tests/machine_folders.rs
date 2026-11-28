//! Phase 4a of docs/post-processor-spec.md: machine folders. An old machine list (tests/fixtures/old-format/machines.json, as main
//! saved it before phase 4a) moves into folders once; every project of tests/data and examples/projects then writes, on each moved
//! machine, the G-code it wrote on that machine before (the old machine put on the project the way the app did, read through
//! `load_project`'s migration); a second load changes nothing.
use putiacnc_core::machines::{apply_to_project, Store};
use putiacnc_core::model::{Machine, ProjectData};
use putiacnc_core::{generate, load_project, Units};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf { PathBuf::from(env!("CARGO_MANIFEST_DIR")) }

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("putia-folders-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn snapshot(d: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(base, &p, out); } else { out.insert(p.strip_prefix(base).unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap()); }
        }
    }
    let mut out = BTreeMap::new();
    walk(d, d, &mut out);
    out
}

/// Every project file of tests/data and examples/projects.
fn projects() -> Vec<(String, String)> {
    let mut v = vec![];
    for dir in ["tests/data", "examples/projects"] {
        for e in fs::read_dir(root().join(dir)).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.ends_with(".project.json") { v.push((n.trim_end_matches(".project.json").to_string(), fs::read_to_string(e.path()).unwrap())); }
        }
    }
    v.sort();
    v
}

/// The project as main put an old machine on it (gui/src/machmgr.rs `apply_machine_job`: the machine's dialect, line numbers and safe Z
/// into the job; the machine copy with its old keys), written as an old project file and loaded by this build.
fn on_old_machine(project: &str, old: &serde_json::Value) -> ProjectData {
    let mut p: serde_json::Value = serde_json::from_str(project).unwrap();
    let d = &mut p["data"];
    let rack = d.get("machine").and_then(|m| m.get("toolTable")).cloned();
    let mut m = old.clone();
    if let Some(r) = rack { m["toolTable"] = r; }
    if let Some(post) = old.get("post") { d["job"]["post"] = post.clone(); }
    d["job"]["numbered"] = old.get("numbered").cloned().unwrap_or(serde_json::Value::Bool(false));
    d["job"]["safe"] = old.get("safe").cloned().unwrap_or(serde_json::json!(5.0));
    d["machine"] = m;
    load_project(&p.to_string()).unwrap().data
}

#[test]
fn an_old_machine_list_moves_into_folders_and_every_project_writes_what_it_wrote() {
    let cfg = temp("gate");
    let old = fs::read_to_string(root().join("tests/fixtures/old-format/machines.json")).unwrap();
    fs::write(cfg.join("machines.json"), &old).unwrap();
    let loaded = Store::load(&cfg);
    assert!(loaded.notes.iter().any(|n| n.contains("machines.json.bak")), "{:?}", loaded.notes);
    let files = snapshot(&cfg);
    assert_eq!(files.keys().cloned().collect::<Vec<_>>(), ["machines.json.bak", "machines/index.json", "machines/m1/machine.json", "machines/m2/machine.json"]);
    // a second load writes nothing and reads the same machines
    let mut again = Store::load(&cfg);
    assert!(again.notes.is_empty(), "{:?}", again.notes);
    assert_eq!(again.machines.list, loaded.machines.list);
    again.store.save(&mut again.machines).unwrap();
    assert_eq!(snapshot(&cfg), files, "migrating twice changes nothing");

    let olds: Vec<serde_json::Value> = serde_json::from_str::<serde_json::Value>(&old).unwrap()["list"].as_array().unwrap().clone();
    let mut n = 0;
    for (name, text) in projects() {
        for (moved, old) in loaded.machines.list.iter().zip(&olds) {
            let before = on_old_machine(&text, old);
            let mut after: ProjectData = load_project(&text).unwrap().data;
            let mut m: Machine = moved.clone();
            if let Some(own) = &after.machine { m.tool_table = own.tool_table.clone(); }
            apply_to_project(&mut after, &m);
            // a machine saved with no dialect took the first project's on main; moved into a folder it is GRBL (the one project here with a
            // dialect of its own shows the difference)
            if old.get("post").is_none() && before.machine.as_ref().unwrap().post.as_deref() != Some("builtin:grbl") {
                assert_eq!((name.as_str(), after.post_name().as_str()), ("rack_two_tools", "GRBL"));
                continue;
            }
            for units in [Units::Metric, Units::Imperial] {
                let (a, b) = (generate(&before, units).unwrap_or_else(|e| panic!("{name}: {e}")), generate(&after, units).unwrap_or_else(|e| panic!("{name}: {e}")));
                assert_eq!(a.lines, b.lines, "{name} on {} ({units:?})", moved.name);
                assert_eq!(a.notes, b.notes, "{name} on {} ({units:?})", moved.name);
                n += 1;
            }
        }
    }
    assert!(n >= 40, "{n} programs");
    let _ = fs::remove_dir_all(&cfg);
}

/// `MIGRATE_CONFIG=<dir> cargo test --test machine_folders -- --ignored migrate_a_config_dir`: moves the old machine list of a config
/// dir into folders, as the app does when it starts (for trying the CLI's `--machine` on them, or the app on a copy of a real config).
#[test]
#[ignore]
fn migrate_a_config_dir() {
    let dir = std::env::var("MIGRATE_CONFIG").expect("MIGRATE_CONFIG=<config dir>");
    let l = Store::load(Path::new(&dir));
    for n in &l.notes { println!("note: {n}"); }
    println!("{} machines: {}", l.machines.list.len(), l.machines.list.iter().map(|m| m.name.clone()).collect::<Vec<_>>().join(", "));
}
