//! Saving keeps every tool an operation references: `tool`, `tool2` (here the V-carve clearing end mill) and `rest` (here the
//! pocket rest tool). The saved file, read back on its own (no tool library), makes the same program as the project in memory,
//! in core and through `patio-gcode`.
use patiocnc_core::ids::OperationId;
use patiocnc_core::model::{Operation, ProjectData, ProjectFile};
use patiocnc_core::opkind::OpKind;
use patiocnc_core::{generate, load_project, project_for_save, save_project, setup, shapes, Units};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn tool_id(d: &ProjectData, name: &str) -> String {
    d.tools
        .iter()
        .find(|t| t.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
        .clone()
}

/// A V-carve with a flat floor cleared by a 2 mm end mill (`tool2`) and a pocket with a 3 mm rest tool (`rest`), next to tools no
/// operation uses.
fn project() -> ProjectFile {
    let mut f = shapes::blank_project();
    f.data.machine = Some(patiocnc_core::model::Machine::default());
    f.data.tools = setup::starter_tools(Default::default());
    f.data.stock.w = 200.0;
    f.data.stock.h = 100.0;
    f.data.stock.t = 12.0;
    let (vbit, flat2, flat3, flat6) = (
        tool_id(&f.data, "90° V-bit (6 mm)"),
        tool_id(&f.data, "2 mm flat end mill"),
        tool_id(&f.data, "3 mm flat end mill"),
        tool_id(&f.data, "6 mm flat end mill"),
    );

    let mut v = shapes::default_op_params(&vbit);
    v.kind = OpKind::VCarve;
    v.depth = 4.0;
    v.flat = Some(1.5);
    v.tool2 = Some(flat2);
    let mut p = shapes::default_op_params(&flat6);
    p.kind = OpKind::Pocket;
    p.depth = 4.0;
    p.rest = Some(flat3);
    f.data.ops.push(Operation {
        name: String::new(),
        id: OperationId::from_wire(1).unwrap(),
        p: v,
    });
    f.data.ops.push(Operation {
        name: String::new(),
        id: OperationId::from_wire(2).unwrap(),
        p,
    });
    f.data.oid = 2;
    f.data.act = OperationId::from_wire(1);
    f.data.loops.push(shapes::new_rect(
        [10.0, 10.0],
        [90.0, 90.0],
        0.0,
        OperationId::from_wire(1),
    ));
    f.data.loops.push(shapes::new_rect(
        [110.0, 10.0],
        [190.0, 90.0],
        0.0,
        OperationId::from_wire(2),
    ));
    patiocnc_core::ids::normalize(&mut f.data);
    f
}

fn tool_lines(lines: &[String]) -> Vec<&String> {
    lines.iter().filter(|l| l.starts_with("(Tool:")).collect()
}

#[test]
fn second_and_rest_tools_survive_the_save_and_the_program_is_unchanged() {
    let f = project();
    let mem = generate(&f.data, Units::Metric).unwrap();
    assert!(
        !mem.notes.iter().any(|n| n.contains("not in the tool list")),
        "{:?}",
        mem.notes
    );
    let tools = tool_lines(&mem.lines);
    for name in ["2 mm flat end mill", "3 mm flat end mill"] {
        assert!(tools.iter().any(|line| line.contains(name)), "{tools:?}");
    }

    let saved = project_for_save(&f, "design");
    assert_eq!(saved.name, "design");
    let mut kept: Vec<&str> = saved.data.tools.iter().map(|t| t.name.as_str()).collect();
    kept.sort();
    assert_eq!(
        kept,
        [
            "2 mm flat end mill",
            "3 mm flat end mill",
            "6 mm flat end mill",
            "90° V-bit (6 mm)"
        ]
    );
    assert!(
        saved.data.tools.len() < f.data.tools.len(),
        "unused tools are still dropped"
    );

    let back = load_project(&save_project(&saved).unwrap()).unwrap();
    let out = generate(&back.data, Units::Metric).unwrap();
    assert_eq!(out.lines, mem.lines);
    assert_eq!(out.notes, mem.notes);

    // what the old save (only `tool`) lost: the V-carve's end mill and the pocket's rest pass
    let mut old = f.data.clone();
    let main: Vec<String> = old.ops.iter().map(|o| o.p.tool.clone()).collect();
    old.tools.retain(|t| main.contains(&t.id));
    let lossy = generate(&old, Units::Metric).unwrap();
    assert_ne!(lossy.lines, mem.lines);
    assert!(
        lossy
            .notes
            .iter()
            .any(|n| n.contains("not in the tool list")),
        "{:?}",
        lossy.notes
    );
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("patio-save-tools-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn cli(input: &Path, out: &Path, cfg: &Path) -> String {
    let o = Command::new(env!("CARGO_BIN_EXE_patio-gcode"))
        .arg(input)
        .arg("-o")
        .arg(out)
        .env("PATIOCNC_CONFIG_DIR", cfg)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn cli_output_of_the_saved_file_equals_the_in_memory_project() {
    let t = temp("cli");
    let cfg = t.join("config");
    fs::create_dir_all(&cfg).unwrap();
    let f = project();
    let (whole, saved) = (t.join("whole.patio"), t.join("saved.patio"));
    fs::write(&whole, save_project(&f).unwrap()).unwrap();
    fs::write(
        &saved,
        save_project(&project_for_save(&f, "saved")).unwrap(),
    )
    .unwrap();
    let (a, b) = (t.join("whole.nc"), t.join("saved.nc"));
    let notes_a = cli(&whole, &a, &cfg);
    let notes_b = cli(&saved, &b, &cfg);
    let (ga, gb) = (
        fs::read_to_string(&a).unwrap(),
        fs::read_to_string(&b).unwrap(),
    );
    assert!(!ga.is_empty());
    assert_eq!(ga, gb);
    assert_eq!(notes_a, notes_b);
    assert!(!notes_b.contains("not in the tool list"), "{notes_b}");
    let _ = fs::remove_dir_all(&t);
}
