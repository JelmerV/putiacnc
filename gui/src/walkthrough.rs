//! The machine manager's walk-through, as a user would do it, by driving the `App` (the calls the buttons make, with frames of the whole window
//! drawn in between): install the TX-35 by importing its `.putiamachine`, set its tool rack from the tool library, change `park_z`, open
//! Test post, export `tests/data/tx35_two_tools.project.json`, and check that the file is, byte for byte (CR LF), what `putia-gcode`
//! writes for the same machine folder.
use crate::app::{App, DlgKind};
use eframe::egui::{self, Pos2, Rect};
use putiacnc_core::machines::{self as machs, Store};
use putiacnc_core::post::{props, PropValue};
use std::path::{Path, PathBuf};

fn root() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("..") }

/// A few frames of the whole window, as the person would see them (panics and egui's own checks would show here).
fn frames(a: &mut App, ctx: &egui::Context, n: usize) {
    for i in 0..n {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(1500.0, 1000.0))), time: Some(0.1 * (i + 1) as f64), ..Default::default() };
        let _ = ctx.run(input, |ctx| a.ui_frame(ctx));
    }
}

/// Ask Cargo for the CLI artifact rather than deriving its path from the GUI test executable.
/// Cargo can place test executables under build/<package>/<hash>/out as well as under deps/.
fn putia_gcode() -> PathBuf {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = std::process::Command::new(cargo)
        .args(["build", "-p", "putiacnc-core", "--bin", "putia-gcode", "--message-format=json"])
        .current_dir(root()).output().unwrap();
    assert!(out.status.success(), "could not build putia-gcode: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find_map(|artifact| {
            if artifact["reason"] != "compiler-artifact" || artifact["target"]["name"] != "putia-gcode" { return None; }
            artifact["executable"].as_str().map(PathBuf::from)
        }).expect("Cargo did not report the putia-gcode executable")
}

#[test]
fn install_the_tx35_set_its_rack_and_park_height_test_its_post_and_export_as_the_cli_does() {
    let tmp = std::env::temp_dir().join(format!("putiacnc-walkthrough-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let mut a = App::new(None);
    // a config folder of its own: the other tests of this process share theirs
    let l = Store::load(&tmp.join("config"));
    a.libs.machines = l.machines;
    a.libs.mach_store = l.store;
    let ctx = egui::Context::default();
    frames(&mut a, &ctx, 2);

    // 1. File → Import machine…: the .putiamachine of examples/machines/tx35; the window shows what it holds, then Import
    let file = tmp.join("tx35.putiamachine");
    std::fs::write(&file, machs::export_folder(&root().join("examples/machines/tx35")).unwrap()).unwrap();
    a.finish_dialog(DlgKind::MachImport, file);
    let p = a.libs.mach_import.as_ref().expect("the import window").preview.clone();
    assert_eq!((p.name.as_str(), p.post_name.as_deref(), p.post_error.as_ref(), p.same_id.as_ref(), p.rack.len()), ("TX-35 ATC", Some("TX-35 ATC"), None, None, 2));
    frames(&mut a, &ctx, 3);
    a.import_pending_machine(false);
    assert!(a.libs.mach_import.is_none() && a.ui.win.machines);
    assert_eq!(a.libs.mach_sel, "tx35");
    let folder = a.libs.mach_store.folder_of("tx35").expect("installed in its folder");
    assert!(folder.join("post.toml").is_file() && folder.join("machine.json").is_file());
    frames(&mut a, &ctx, 3);

    // 2. the comparison project: its machine is the installed TX-35 (the same post: no question)
    a.open(root().join("tests/data/tx35_two_tools.project.json").to_str().unwrap());
    assert!(a.libs.post_question.is_none(), "{:?}", a.libs.post_question.as_ref().map(|q| &q.diff));
    assert_eq!(a.doc.data().machine.as_ref().map(|m| m.id.as_str()), Some("tx35"));

    // 3. the Tool rack tab: emptied, then two slots added and their tools picked from the library by name (the rack stores ids)
    a.libs.mach_sel = "tx35".into();
    a.libs.mach_tab = crate::machmgr::MachTab::Rack;
    a.libs.machines.get_mut("tx35").unwrap().tool_table.clear();
    a.machine_edited();
    frames(&mut a, &ctx, 2);
    // the library may have several tools of one name: the picker offers the job's own first, and those are the ones picked
    let lib = a.libs.tool_libs.current().tools.clone();
    let used: Vec<String> = a.doc.data().ops.iter().map(|o| o.p.tool.clone()).collect();
    let id_of = |name: &str| lib.iter().find(|t| t.name == name && used.contains(&t.id)).map(|t| t.id.clone()).unwrap_or_else(|| panic!("no {name} of the job in the library"));
    for (name, slot) in [("6 mm flat end mill", 11u16), ("3 mm flat end mill", 10)] {
        let m = a.libs.machines.get_mut("tx35").unwrap();
        let n = putiacnc_core::toolnum::free_slot(&m.tool_table);
        m.tool_table.push(putiacnc_core::model::ToolSlot { tool_id: id_of(name), number: n, length_offset: None });
        m.tool_table.last_mut().unwrap().number = slot;
        a.machine_edited();
    }
    assert!(putiacnc_core::toolnum::rack_problems(&a.libs.machines.get("tx35").unwrap().tool_table, &lib).iter().all(|p| p.is_empty()));
    assert_eq!(a.doc.data().machine.as_ref().unwrap().tool_table.iter().map(|s| s.number).collect::<Vec<_>>(), vec![11, 10], "the project's copy has the rack");
    frames(&mut a, &ctx, 2);

    // 4. the Post tab: park_z typed as 31.5 (the form reads the field and checks it as the export does)
    a.libs.mach_tab = crate::machmgr::MachTab::Post;
    {
        let post = putiacnc_core::post::for_machine(a.libs.machines.get("tx35").unwrap()).unwrap();
        let def = putiacnc_core::post::Post::properties(&*post).iter().find(|d| d.key == "park_z").unwrap().clone();
        assert!(props::parse_input(&def, "high", 1.0).and_then(|v| post.check_prop("park_z", &v)).is_err(), "a wrong value is not saved");
        let v = props::parse_input(&def, "31.5", 1.0).and_then(|v| post.check_prop("park_z", &v)).unwrap();
        machs::set_prop(a.libs.machines.get_mut("tx35").unwrap(), "park_z", v);
    }
    a.machine_edited();
    assert_eq!(a.doc.data().machine.as_ref().unwrap().post_props.get("park_z"), Some(&PropValue::Number(31.5)));
    frames(&mut a, &ctx, 2);

    // 5. Test post: the window, and the report it shows (the --check-post report of the same machine)
    a.ui.win.test_post = true;
    frames(&mut a, &ctx, 3);
    assert!(a.ui.win.test_post);
    let r = putiacnc_core::post::check::check_machine(a.libs.machines.get("tx35").unwrap(), &folder.display().to_string(), putiacnc_core::Units::Metric).unwrap();
    assert!(r.summary.iter().any(|l| l.starts_with("property park_z = 29.52, the machine's: 31.5")), "{:?}", r.summary);
    assert!(r.program.iter().any(|l| l == "G43H1"), "{:?}", r.program);
    a.ui.win.test_post = false;
    a.ui.win.machines = false;
    frames(&mut a, &ctx, 2);
    a.save_machines();

    // 6. Export G-code… as one file
    a.start_generation();
    a.finish_generation();
    assert!(a.tp.state.output.is_some(), "{:?}", a.tp.state.gen_error);
    a.ui.export_split = putiacnc_core::split::Split::One;
    let gui = tmp.join("gui.nc");
    a.finish_dialog(DlgKind::ExportGcode, gui.clone());
    for _ in 0..200 { if !a.poll_export() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    let got = std::fs::read(&gui).expect("the app wrote the file");

    // 7. putia-gcode with the installed folder: the same bytes
    let cli = tmp.join("cli.nc");
    let out = std::process::Command::new(putia_gcode()).arg(root().join("tests/data/tx35_two_tools.project.json")).arg("--machine").arg(&folder).arg("-o").arg(&cli).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let want = std::fs::read(&cli).unwrap();
    assert_eq!(got, want, "the app's file and putia-gcode's differ");
    let text = String::from_utf8(got).unwrap();
    assert_eq!(text.matches("\r\n").count(), text.matches('\n').count(), "CR LF after every line");
    assert!(text.ends_with("\r\n") && text.contains("M06T11\r\nG43H11\r\n") && text.contains("G0Z31.500\r\nG0X0.000Y0.000\r\nM30\r\n"), "{}", &text[text.len().saturating_sub(120)..]);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Export G-code… as one file, and the bytes written.
fn export_bytes(a: &mut App, path: &Path) -> Vec<u8> {
    a.start_generation();
    a.finish_generation();
    assert!(a.tp.state.output.is_some(), "{:?}", a.tp.state.gen_error);
    a.ui.export_split = putiacnc_core::split::Split::One;
    a.finish_dialog(DlgKind::ExportGcode, path.to_path_buf());
    for _ in 0..200 { if !a.poll_export() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    std::fs::read(path).expect("the app wrote the file")
}

#[test]
fn make_a_part_place_it_twice_edit_it_in_place_skip_one_and_export_it_as_its_shapes() {
    use crate::app::Step;
    use std::collections::BTreeSet;
    let tmp = std::env::temp_dir().join(format!("putiacnc-walkthrough-parts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let ctx = egui::Context::default();
    let mut a = App::new(None);
    a.open(root().join("tests/data/two_ops_toolchange.project.json").to_str().unwrap());
    a.ui.step = Step::Design;
    frames(&mut a, &ctx, 2);
    let shapes = a.doc.data().loops.len();

    // 1. select everything and Make part (Ctrl+Shift+P): one instance, selected, where the shapes were
    let all: BTreeSet<u64> = a.doc.data().loops.iter().map(|l| l.id).collect();
    a.doc.set_selection(all);
    a.make_part_from_selection();
    let first = a.selected_instance().expect("the new instance is selected");
    assert!(a.doc.data().loops.is_empty() && a.doc.data().parts.len() == 1);
    frames(&mut a, &ctx, 2);

    // 2. Duplicate: a second instance, which the object list shows under the Part
    a.duplicate_selection();
    let second = a.selected_instance().expect("the copy is selected");
    assert_ne!(first, second);
    assert_eq!(a.doc.data().instances.len(), 2);
    frames(&mut a, &ctx, 2);

    // 3. double-click the first: the Part opens in place; nudge a shape 1 mm; Done
    a.enter_part_edit(first);
    assert!(a.part_editing());
    frames(&mut a, &ctx, 3);
    let one = a.doc.data().loops[0].id;
    a.doc.set_selection(BTreeSet::from([one]));
    a.nudge(1.0, 0.0);
    frames(&mut a, &ctx, 2);
    a.finish_part_edit();
    assert!(!a.part_editing());
    assert_eq!(a.doc.history().undo.last().and_then(|s| s.label.clone()), Some(format!("Edit part {}", a.doc.data().parts[0].name)));
    frames(&mut a, &ctx, 2);

    // 4. Skip cutting on the copy: it is left out of the cut, then put back
    a.doc.set_selection(BTreeSet::from([second]));
    a.toggle_skip_selection();
    assert_eq!(putiacnc_core::expand::cutting(a.doc.data()).loops.len(), shapes, "only the first instance is cut");
    frames(&mut a, &ctx, 2);
    a.toggle_skip_selection();

    // 5. Save as, open again: the Part and both instances come back
    a.finish_dialog(DlgKind::SaveAs, tmp.join("parts"));
    let mut b = App::new(None);
    b.open(tmp.join("parts.putia").to_str().unwrap());
    assert_eq!((b.doc.data().parts.len(), b.doc.data().instances.len()), (1, 2));
    assert_eq!(b.doc.data().parts, a.doc.data().parts);

    // 6. the exported G-code is, byte for byte, the G-code of the same instances broken into plain shapes
    a.ui.step = Step::Export;
    frames(&mut a, &ctx, 2);
    let with_parts = export_bytes(&mut a, &tmp.join("parts.nc"));
    a.ui.step = Step::Design;
    for i in [first, second] {
        a.doc.set_selection(BTreeSet::from([i]));
        a.break_selection();
    }
    assert!(a.doc.data().parts.is_empty() && a.doc.data().loops.len() == 2 * shapes);
    a.ui.step = Step::Export;
    frames(&mut a, &ctx, 2);
    let plain = export_bytes(&mut a, &tmp.join("plain.nc"));
    assert!(!with_parts.is_empty());
    assert_eq!(String::from_utf8_lossy(&with_parts), String::from_utf8_lossy(&plain));
    let _ = std::fs::remove_dir_all(&tmp);
}
