//! File → Export app setup… and File → Import app setup…: the whole setup of the app (the settings, the tool libraries, the machines
//! with their tool racks and their own posts, the remembered window arrangements) in one file, and back again in one click.
//!
//! The format and the rules that keep it safe are the core's (`putiacnc_core::backup`); this is the app's side: the file dialogs, the
//! window that says what a file holds before anything is written, and the restore that puts the setup back into the running app.
use crate::app::App;
use eframe::egui;
use putiacnc_core::backup::{self, Bundle, Manifest};
use putiacnc_core::i18n::{tr, tr_f, tr_n};

/// A setup backup read and waiting for the person's answer.
#[derive(Debug, Clone)]
pub struct Pending {
    pub path: std::path::PathBuf,
    pub bundle: Bundle,
    pub manifest: Manifest,
}

/// What a file holds, as the import window shows it.
pub struct Summary {
    /// When the file was made and with which version of the app.
    pub made: String,
    /// Whether the file has the settings.
    pub settings: bool,
    /// The tool libraries: their name and how many tools they hold.
    pub libs: Vec<(String, usize)>,
    /// The machines: their name, their post and how many slots their rack has.
    pub machines: Vec<(String, String, usize)>,
    /// Whether the file has the remembered window arrangements.
    pub workspaces: bool,
}

impl Summary {
    /// Reads what the file holds. The bundle is already checked (it is ours), so this only reads.
    pub fn of(bundle: &Bundle, manifest: &Manifest) -> Summary {
        let libs = bundle.get(backup::TOOL_LIBS).and_then(|t| serde_json::from_str::<putiacnc_core::toollib::ToolLibs>(t).ok())
            .map(|l| l.libs.iter().map(|lib| (lib.name.clone(), lib.tools.len())).collect())
            .unwrap_or_default();
        let machines = machine_folders(bundle).into_iter().map(|(folder, text)| {
            let m: Option<putiacnc_core::model::Machine> = serde_json::from_str(&text).ok();
            let (name, post) = match &m {
                Some(m) => (if m.name.is_empty() { folder.clone() } else { m.name.clone() }, match m.post.as_deref() {
                    Some("local") => tr("its own post").into(),
                    Some(p) => p.strip_prefix("builtin:").unwrap_or(p).to_string(),
                    None => tr("no post").into(),
                }),
                None => (folder.clone(), tr("cannot be read").into()),
            };
            let rack = m.map(|m| m.tool_table.len()).unwrap_or(0);
            (name, post, rack)
        }).collect();
        Summary {
            made: format!("{}, PutiaCNC {}", when(manifest.created), manifest.app_version),
            settings: bundle.has(backup::SETTINGS),
            libs,
            machines,
            workspaces: bundle.has(backup::WORKSPACES),
        }
    }
}

/// The machine folders of a bundle: the folder name and the machine's own text.
fn machine_folders(bundle: &Bundle) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for (path, text) in &bundle.files {
        let Some(rest) = path.strip_prefix(&format!("{}/", backup::MACHINES)) else { continue };
        let Some((folder, file)) = rest.split_once('/') else { continue };
        if file == putiacnc_core::machines::MACHINE_JSON { out.push((folder.to_string(), text.clone())); }
    }
    out.sort();
    out
}

/// The moment of the export, as a date and a time.
fn when(created: u64) -> String {
    // seconds since 1970 as a plain date and time; the app has no date formatter of its own
    let days = (created / 86400) as i64;
    let secs = created % 86400;
    let (h, m) = (secs / 3600, (secs % 3600) / 60);
    // days since 1970 to a year, a month and a day (the civil-from-days rule of Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}")
}

impl App {
    /// The folder the setup backup files are written to and read from: the folder machine files were last used in, else the home folder.
    pub fn setup_dir(&self) -> Option<std::path::PathBuf> {
        crate::prefs::existing_dir(&self.ui.prefs.dir_machine)
            .or_else(|| crate::prefs::existing_dir(&self.ui.prefs.dir_project))
            .or_else(dirs_home)
    }

    /// File → Export app setup…: a file dialog for the setup backup.
    pub fn export_setup_dialog(&mut self) {
        let dir = self.setup_dir();
        self.spawn_dialog(crate::app::DlgKind::SetupExport, move || {
            let mut d = rfd::FileDialog::new().add_filter(tr("Setup backup"), &[backup::EXTENSION]).set_file_name(format!("setup.{}", backup::EXTENSION));
            if let Some(dir) = dir { d = d.set_directory(dir); }
            d.save_file()
        });
    }

    /// File → Import app setup…: a file dialog for the setup backup.
    pub fn import_setup_dialog(&mut self) {
        let dir = self.setup_dir();
        self.spawn_dialog(crate::app::DlgKind::SetupImport, move || {
            let mut d = rfd::FileDialog::new().add_filter(tr("Setup backup"), &[backup::EXTENSION]);
            if let Some(dir) = dir { d = d.set_directory(dir); }
            d.pick_file()
        });
    }

    /// Writes the whole setup as one file.
    pub fn finish_setup_export(&mut self, mut p: std::path::PathBuf) {
        if p.extension().is_none() { p.set_extension(backup::EXTENSION); }
        // the machines and the tool libraries are saved when the pointer is up: the export writes them first, so the file has what is on screen
        self.save_machines();
        self.save_tool_libs();
        let Some(config) = crate::toolmgr::config_dir() else {
            self.say(crate::app::Level::Error, tr("There is no config folder to export.").to_string());
            return;
        };
        let mut bundle = backup::collect(&config);
        // the settings of the app as they are right now: the file on disk can be a frame old
        if let Ok(json) = serde_json::to_string_pretty(&self.ui.prefs) { bundle.put(backup::SETTINGS, &json); }
        bundle.put(backup::MANIFEST, &Manifest::now(env!("CARGO_PKG_VERSION")).to_json());
        let r = bundle.to_zip().and_then(|bytes| putiacnc_core::persist::write_atomic(&p, &bytes).map_err(|e| e.to_string()));
        match r {
            Ok(()) => self.say(crate::app::Level::Info, tr_f("Exported your setup to {file}.", &[("file", &p.display().to_string())])),
            Err(e) => self.say(crate::app::Level::Error, tr_f("Could not export your setup: {e}", &[("e", &e)])),
        }
    }

    /// Reads a setup backup for the import window (nothing is restored yet).
    pub fn read_setup_import(&mut self, path: std::path::PathBuf) {
        let r = std::fs::read(&path).map_err(|e| e.to_string())
            .and_then(|bytes| Bundle::from_zip(&bytes))
            .and_then(|bundle| {
                let manifest = bundle.manifest().ok_or_else(|| tr("This is not a PutiaCNC setup backup.").to_string())?;
                Ok((bundle, manifest))
            });
        match r {
            Ok((bundle, manifest)) => { self.ui.setup_import = Some(Pending { path, bundle, manifest }); }
            Err(e) => self.say(crate::app::Level::Error, tr_f("Could not read {file}: {e}", &[("file", &path.display().to_string()), ("e", &e)])),
        }
    }

    /// Puts the setup of the file back into the app: the settings, the tool libraries and the machines.
    pub fn restore_setup(&mut self) {
        let Some(p) = self.ui.setup_import.take() else { return };
        let Some(config) = crate::toolmgr::config_dir() else {
            self.say(crate::app::Level::Error, tr("There is no config folder to restore into.").to_string());
            return;
        };
        // the window's place and the recent projects belong to this computer, not to the file
        let window = self.ui.prefs.window.clone();
        let recent = self.ui.prefs.recent.clone();
        if let Err(e) = backup::restore(&p.bundle, &config) {
            self.say(crate::app::Level::Error, tr_f("Could not restore your setup: {e}", &[("e", &e)]));
            return;
        }
        // the settings of the file, except the two that belong to this computer
        let mut s = crate::prefs::load();
        s.window = window;
        s.recent = recent;
        crate::prefs::save(&s);
        self.ui.prefs = s.clone();
        self.ui.prefs_saved = s;
        self.apply_prefs();
        // the tool libraries and the machines of the file
        self.libs.tool_libs = crate::toolmgr::load_tool_libs();
        let loaded = crate::machmgr::load_machines();
        self.libs.machines = loaded.machines;
        self.libs.mach_store = loaded.store;
        self.libs.mach_sel = self.libs.machines.def.clone();
        self.libs.libs_dirty = false;
        self.libs.machines_dirty = false;
        // the remembered window arrangements of the file
        self.ui.workspaces = crate::wsui::load();
        // the open project follows the restored setup, as it does when the tool library or the machine list is edited
        self.after_lib_switch(None);
        self.sync_machine();
        self.tp.state.gen_pending = true;
        let s = Summary::of(&p.bundle, &p.manifest);
        self.say(crate::app::Level::Info, tr_f("Your setup is restored: {what}.", &[("what", &restored_sentence(&s))]));
    }
}

/// The home folder, when there is one.
fn dirs_home() -> Option<std::path::PathBuf> { std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|p| p.is_dir()) }

/// The window of File → Import app setup…: what the file holds, and the button that restores it.
pub fn window(ctx: &egui::Context, app: &mut App) -> bool {
    let Some(p) = app.ui.setup_import.clone() else { return false };
    let s = Summary::of(&p.bundle, &p.manifest);
    let mut cancel = false;
    let mut go = false;
    let file = p.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    egui::Window::new("Import app setup").frame(crate::csd::dialog_frame(ctx)).constrain_to(crate::csd::dialog_bounds(ctx)).title_bar(false).collapsible(false).movable(false).resizable(false)
        .pivot(egui::Align2::CENTER_CENTER).current_pos(crate::csd::spot(ctx, "Import app setup", ctx.screen_rect().center())).show(ctx, crate::csd::trapped(|ui| {
        let w = crate::csd::dialog_w(520.0);
        ui.set_width(w);
        if crate::csd::dialog_header(ui, tr("Restore your app setup"), true) { cancel = true; }
        ui.add(egui::Label::new(egui::RichText::new(crate::widgets::elide_text(ui, &file, w - 8.0)).monospace().weak()));
        ui.add_space(6.0);
        crate::csd::scroll(ui, 260.0, |ui| {
            egui::Grid::new("setup_import").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label(egui::RichText::new(tr("Made")).strong());
                ui.add(egui::Label::new(&s.made).wrap(true));
                ui.end_row();
                ui.label(egui::RichText::new(tr("Settings")).strong());
                if s.settings { ui.label(tr("your preferences and your choices")); } else { ui.weak(tr("none")); }
                ui.end_row();
                ui.label(egui::RichText::new(tr("Tool libraries")).strong());
                if s.libs.is_empty() { ui.weak(tr("none")); } else {
                    ui.vertical(|ui| {
                        for (name, n) in &s.libs {
                            let tools = tr_n(*n as u64, "{n} tool", "{n} tools");
                            ui.add(egui::Label::new(format!("{name} ({tools})")).wrap(true));
                        }
                    });
                }
                ui.end_row();
                ui.label(egui::RichText::new(tr("Machines")).strong());
                if s.machines.is_empty() { ui.weak(tr("none")); } else {
                    ui.vertical(|ui| {
                        for (name, post, rack) in &s.machines {
                            let rack = if *rack == 0 { String::new() } else { format!(", {}", tr_n(*rack as u64, "{n} slot in its rack", "{n} slots in its rack")) };
                            ui.add(egui::Label::new(format!("{name} ({post}{rack})")).wrap(true));
                        }
                    });
                }
                ui.end_row();
                ui.label(egui::RichText::new(tr("Window layouts")).strong());
                if s.workspaces { ui.label(tr("the layout of each project")); } else { ui.weak(tr("none")); }
                ui.end_row();
            });
            ui.add_space(8.0);
            let col = crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode);
            ui.add(egui::Label::new(egui::RichText::new(tr("Restoring replaces your current setup: the settings, the tool libraries and the machines. The setup it replaces is kept in the config folder, not deleted.")).color(col)).wrap(true));
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(tr("Restore")).fill(ui.visuals().selection.bg_fill)).clicked() { go = true; }
                if ui.button(tr("Cancel")).clicked() { cancel = true; }
            });
        });
        ui.add_space(4.0);
    }));
    if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { app.ui.setup_import = None; }
    if go { app.restore_setup(); }
    go
}

/// A sentence about what was restored: how many tool libraries and machines the file held.
pub fn restored_sentence(s: &Summary) -> String {
    let libs = s.libs.len();
    let machines = s.machines.len();
    format!("{}, {}", tr_n(libs as u64, "{n} tool library", "{n} tool libraries").replace("{n}", &libs.to_string()), tr_n(machines as u64, "{n} machine", "{n} machines").replace("{n}", &machines.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_moment_of_the_export_is_a_date_and_a_time() {
        assert_eq!(when(0), "1970-01-01 00:00");
        assert_eq!(when(1_700_000_000), "2023-11-14 22:13");
    }

    #[test]
    fn a_summary_says_what_the_file_holds() {
        let mut b = Bundle::new();
        b.put(backup::MANIFEST, &Manifest::now("0.8.0").to_json());
        b.put(backup::SETTINGS, "{}");
        b.put(backup::TOOL_LIBS, r#"{"app":"putia-cnc-toollibs","v":1,"cur":"l","libs":[{"id":"l","name":"My tools","tools":[{"id":"t","dia":3.0,"rpm":1000,"feed":100,"plunge":50,"so":50,"pd":1}]}]}"#);
        b.put("machines/index.json", "{}");
        b.put("machines/shop/machine.json", r#"{"id":"m","name":"Shop","rapid":1000.0,"tsc":1.0,"x":300.0,"y":200.0,"z":50.0,"post":"builtin:grbl","toolTable":[{"tool_id":"t","number":1}]}"#);
        let m = Manifest::now("0.8.0");
        let s = Summary::of(&b, &m);
        assert!(s.settings);
        assert_eq!(s.libs, vec![("My tools".to_string(), 1)]);
        assert_eq!(s.machines.len(), 1);
        assert_eq!(s.machines[0].0, "Shop");
        assert_eq!(s.machines[0].2, 1, "the rack has one slot");
        assert!(!s.workspaces);
    }

    /// The whole way round: the setup of the app goes into one file and comes back, in the running app.
    #[test]
    fn the_setup_survives_the_way_round() {
        let mut a = App::new(None);
        // a tool library and a machine of the person's own
        a.libs.tool_libs.libs[0].name = "My tools".into();
        a.libs.tool_libs.libs[0].tools.truncate(2);
        a.save_tool_libs();
        let machine = putiacnc_core::model::Machine { id: "shop".into(), name: "Shop".into(), ..Default::default() };
        a.libs.machines.list.push(machine);
        a.libs.machines.def = "shop".into();
        a.save_machines();

        // export
        let out = std::env::temp_dir().join(format!("putiacnc-setup-test-{}.putiabackup", std::process::id()));
        a.finish_setup_export(out.clone());
        assert!(out.is_file(), "the export wrote a file");

        // the app's setup is gone: a different library, no machine of that name
        a.libs.tool_libs.libs[0].name = "Other tools".into();
        a.save_tool_libs();
        a.libs.machines.list.clear();
        a.save_machines();

        // import
        a.read_setup_import(out.clone());
        assert!(a.ui.setup_import.is_some(), "the file was read");
        a.restore_setup();
        assert!(a.ui.setup_import.is_none(), "the import window is closed");
        assert_eq!(a.libs.tool_libs.libs[0].name, "My tools", "the library is back");
        assert_eq!(a.libs.tool_libs.libs[0].tools.len(), 2, "with its tools");
        assert!(a.libs.machines.list.iter().any(|x| x.name == "Shop"), "the machine is back: {:?}", a.libs.machines.list.iter().map(|x| &x.name).collect::<Vec<_>>());
        let _ = std::fs::remove_file(&out);
    }
}
