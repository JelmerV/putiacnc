//! Machine manager: the list of machines (name, rapid rate, time correction, work area) and the
//! dialog to edit them, like the browser app's "Machines" dialog.
use putiacnc_core::i18n::{tr, tr_f, tr_n};
use crate::csd::ShowFollowing;
use crate::widgets::Tip;
use crate::app::App;
use crate::toolmgr::{config_dir, rlabel};
use eframe::egui::{self, Align, Color32, Layout, Sense, Ui};
use putiacnc_core::machines::{self as machs, Loaded, Store};
use putiacnc_core::post::{PropValue, ARCS, END_CODE, LINE_NUMBERS, START_CODE};
use putiacnc_core::toollib::SPEED_UNITS;

/// The machine list from its folders (`<config dir>/machines/`); the first time, an old `machines.json` moves into folders (kept as
/// `machines.json.bak`). Without a config dir: the default list, kept in memory only.
pub fn load_machines() -> Loaded {
    match config_dir() {
        Some(c) => Store::load(&c),
        None => Loaded { machines: Default::default(), store: Store::none(), notes: vec![] },
    }
}

impl App {
    pub fn save_machines(&mut self) {
        self.machines_dirty = false;
        let mut copy = self.machines.clone();
        copy.repair();
        let r = self.mach_store.save(&mut copy);
        // a machine that just got its folder: its own post now names that folder
        for m in self.machines.list.iter_mut() {
            if let (Some(p), Some(c)) = (m.post_package.as_mut(), copy.get(&m.id).and_then(|c| c.post_package.as_ref())) { p.folder = c.folder.clone(); }
        }
        if let Err(e) = r { self.mach_msg = tr_f("Could not save the machines: {e}", &[("e", &e)]); }
    }

    /// Make the project's machine match the list: a machine the project brings along is added,
    /// otherwise the project uses the default machine.
    pub fn sync_machine(&mut self) {
        if let Some(m) = self.project.data.machine.clone() { self.machines.adopt(&m); }
        let id = self.project.data.machine.as_ref().map(|m| m.id.clone()).filter(|id| self.machines.get(id).is_some())
            .unwrap_or_else(|| self.machines.def.clone());
        self.fill_machine_from_job(&id);
        // the project's own copy of a machine's post that differs from the one in the machine's folder: the folder's is used from now on
        // (asking whether to update the project is phase 4c)
        if let Some(copy) = &self.project.data.machine {
            if let Some(n) = machs::installed_post_note(copy, &self.machines) {
                let _ = n;
                self.mach_msg = tr_f("This project had another version of the post of \"{name}\": the one in the machine's folder is used now.", &[("name", &copy.name)]);
                self.say(crate::app::Level::Warning, self.mach_msg.clone());
            }
        }
        machs::apply_to_project(&mut self.project.data, self.machines.resolve(&id));
        self.apply_machine_units();
        self.gen_pending = true;
        self.machines_dirty = true;
    }

    /// The user picked another machine for this project.
    pub fn set_machine(&mut self, id: &str) {
        if self.machines.get(id).is_none() { return; }
        self.machines.def = id.to_string();
        self.fill_machine_from_job(id);
        machs::apply_to_project(&mut self.project.data, self.machines.resolve(id));
        self.apply_machine_units();
        self.modified = true;
        self.gen_pending = true;
        self.machines_dirty = true;
    }

    /// A machine saved before safe Z and the units moved onto it takes them from the project that uses it first.
    fn fill_machine_from_job(&mut self, id: &str) {
        let (safe, imperial) = (self.project.data.job.safe, self.imperial);
        if let Some(m) = self.machines.list.iter_mut().find(|m| m.id == id) {
            if m.safe.is_none() { m.safe = Some(if safe > 0.0 { safe } else { 5.0 }); }
            if m.inches.is_none() { m.inches = Some(imperial); }
        }
    }

    /// The machine decides the project's post (and its property values, the tool rack, the machine's own post package) and its safe Z:
    /// the project's machine copy again from itself (`machines::apply_to_project`).
    pub fn apply_machine_job(&mut self) {
        let Some(m) = self.project.data.machine.clone() else { return };
        machs::apply_to_project(&mut self.project.data, &m);
    }

    /// The machine's G-code units become the current choice (the G-code tab can still change it for the session).
    fn apply_machine_units(&mut self) {
        // the machine's units are the units of everything: the G-code, and the lengths and speeds the app shows (File > Preferences > Units can still
        // change the display afterwards)
        if let Some(i) = self.project.data.machine.as_ref().and_then(|m| m.inches) { self.imperial = i; self.disp_in = i; }
        // test hook: the display units win (see `PUTIACNC_UNITS`)
        if let Ok(u) = std::env::var("PUTIACNC_UNITS") { self.disp_in = u == "in"; }
    }

    /// Writes the selected machine's folder as one `.putiamachine` file (its post included).
    pub fn finish_mach_export(&mut self, mut p: std::path::PathBuf) {
        if p.extension().is_none() { p.set_extension(machs::EXTENSION); }
        let id = self.mach_sel.clone();
        self.save_machines();
        let name = self.machines.resolve(&id).name.clone();
        let r = self.mach_store.folder_of(&id).ok_or_else(|| tr("The machine has no folder yet.").to_string())
            .and_then(|dir| machs::export_folder(&dir)).and_then(|bytes| std::fs::write(&p, bytes).map_err(|e| e.to_string()));
        self.mach_msg = match r {
            Ok(()) => tr_f("Exported \"{name}\".", &[("name", &name)]),
            Err(e) => tr_f("Could not export: {e}", &[("e", &e)]),
        };
    }

    /// Adds the machine of a `.putiamachine` file (its folder is written at once), or the machines of an older machine file (`.json`).
    pub fn finish_mach_import(&mut self, p: std::path::PathBuf) {
        let zipped = p.extension().is_some_and(|e| e.eq_ignore_ascii_case(machs::EXTENSION));
        let r = if zipped {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| self.mach_store.import(&mut self.machines, &b, &stem)).map(|i| (i.id, 1, i.notes))
        } else {
            std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| self.machines.import(&s)).map(|(id, n)| (id, n, vec![]))
        };
        match r {
            Ok((id, n, notes)) => {
                self.mach_sel = id;
                self.mach_msg = std::iter::once(tr_n(n as u64, "Imported {n} machine.", "Imported {n} machines.")).chain(notes).collect::<Vec<_>>().join(" ");
                self.machines_dirty = true;
            }
            Err(e) => self.mach_msg = e,
        }
    }

    /// Call after editing a machine in the manager.
    fn machine_edited(&mut self) {
        let cur = self.project.data.machine.as_ref().map(|m| m.id.clone()).unwrap_or_default();
        if let Some(m) = self.machines.get(&cur) {
            let copy = machs::project_copy(m);
            if self.project.data.machine.as_ref() != Some(&copy) {
                let units_changed = self.project.data.machine.as_ref().map(|p| p.inches) != Some(m.inches);
                machs::apply_to_project(&mut self.project.data, &copy);
                if units_changed { self.apply_machine_units(); }
                self.modified = true;
                self.gen_pending = true;
            }
        }
        self.machines_dirty = true;
    }
}

pub fn machine_manager(ctx: &egui::Context, app: &mut App) {
    if !app.machines_open { return; }
    let mut open = true;
    let mut close = false;
    crate::csd::tall_dialog(ctx, "Machines", egui::Window::new("Machines").frame(crate::csd::dialog_frame(ctx)).constrain_to(crate::csd::dialog_bounds(ctx)).title_bar(false).collapsible(false).movable(false).resizable(true)
        .default_size([830.0, 580.0]).min_width(830.0).max_width(830.0).min_height(320.0), 830.0, 580.0)
        .pivot(egui::Align2::CENTER_CENTER).current_pos(crate::csd::spot(ctx, "Machines", ctx.screen_rect().center()))
        .show(ctx, crate::csd::trapped(|ui| {
            if crate::csd::dialog_header(ui, tr("Machines"), true) { close = true; }
            body(ui, app);
        }));
    if close { open = false; }
    if !open {
        app.machines_open = false;
        app.machines.repair();
        app.sync_machine();
        app.save_machines();
    }
}

fn body(ui: &mut Ui, app: &mut App) {
    if app.machines.get(&app.mach_sel).is_none() { app.mach_sel = app.project.data.machine.as_ref().map(|m| m.id.clone()).unwrap_or_else(|| app.machines.def.clone()); }
    // the list and the form each scroll on their own, as tall as the window leaves room for (the footer takes the rest)
    // the paste box takes room too: counted here, or the window grows with it, which leaves more room, which grows the list... and it flickers
    let extra = if app.grbl_paste.is_some() { 190.0 } else { 0.0 };
    let h = (ui.available_height() - 100.0 - extra).clamp(120.0, (ui.ctx().screen_rect().height() - 240.0 - extra).max(160.0));
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(260.0, h), Layout::top_down(Align::LEFT), |ui| list(ui, app, h));
        let (sep, _) = ui.allocate_exact_size(egui::vec2(8.0, h), Sense::hover());
        ui.painter().line_segment([egui::pos2(sep.center().x, sep.min.y), egui::pos2(sep.center().x, sep.max.y)], ui.visuals().widgets.noninteractive.bg_stroke);
        let w = ui.available_width().max(380.0);
        ui.allocate_ui_with_layout(egui::vec2(w, h), Layout::top_down(Align::LEFT), |ui| {
            egui::ScrollArea::vertical().id_source("machform").max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show_following(ui, |ui| form(ui, app));
        });
    });
    ui.add_space(6.0);
    let (ln, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment([ln.left_center(), ln.right_center()], ui.visuals().widgets.noninteractive.bg_stroke);
    ui.add_space(8.0);
    paste_panel(ui, app);
    footer(ui, app);
    ui.add_space(8.0);
    let used = app.project.data.machine.as_ref().map(|p| p.id == app.mach_sel).unwrap_or(false);
    ui.weak(if !app.mach_msg.is_empty() { app.mach_msg.as_str() } else if used { tr("Used by the current project. Machines are saved automatically.") } else { tr("Machines are saved automatically.") });
}

/// The box for pasting a Grbl `$$` dump, with the button that turns it into a machine.
fn paste_panel(ui: &mut Ui, app: &mut App) {
    let Some(text) = app.grbl_paste.as_mut() else { return };
    ui.label(tr("Paste what Grbl prints for $$ (send $$ from any sender, copy the lines):"));
    egui::ScrollArea::vertical().id_source("grblpaste").max_height(110.0).show(ui, |ui| {
        ui.add(egui::TextEdit::multiline(text).desired_rows(5).desired_width(f32::INFINITY).font(egui::TextStyle::Monospace).hint_text("$110=3000.000\n$111=3000.000\n$130=300.000 ..."));
    });
    let dump = text.clone();
    ui.horizontal(|ui| {
        if ui.add_enabled(!dump.trim().is_empty(), egui::Button::new(tr("Make machine"))).clicked() {
            match putiacnc_core::grblsettings::machine_from_dump(&dump) {
                Ok(m) => {
                    app.mach_sel = app.machines.push_unique(m);
                    app.mach_msg = tr("Machine made from the $$ settings. Give it a name and check the values.").into();
                    app.grbl_paste = None;
                    app.machine_edited();
                }
                Err(e) => app.mach_msg = e,
            }
        }
        if ui.button(tr("Cancel")).clicked() { app.grbl_paste = None; }
    });
    ui.add_space(6.0);
}

fn footer(ui: &mut Ui, app: &mut App) {
    let sname = app.tool_speed().0;
    ui.horizontal(|ui| {
        if app.confirm_mach_del {
            ui.colored_label(crate::msg::colour(crate::app::Level::Error, ui.visuals().dark_mode), tr("Delete this machine?"));
            if ui.button(tr("Delete")).clicked() {
                let id = app.mach_sel.clone();
                match app.machines.delete(&id) {
                    Ok(next) => {
                        app.mach_sel = next;
                        // a project that used it moves to the default machine
                        if app.project.data.machine.as_ref().map(|p| p.id == id).unwrap_or(false) {
                            app.sync_machine();
                            app.modified = true;
                            app.mach_msg = tr("The project now uses another machine.").into();
                        } else { app.mach_msg.clear(); }
                        app.machines_dirty = true;
                    }
                    Err(e) => app.mach_msg = e,
                }
                app.confirm_mach_del = false;
                return;
            }
            if ui.button(tr("Cancel")).clicked() { app.confirm_mach_del = false; }
        } else {
            ui.menu_button(tr("+ New machine"), |ui| {
                ui.style_mut().wrap = Some(false);
                ui.set_min_width(200.0);
                if ui.button(tr("Blank machine")).clicked() {
                    let id = app.machines.add(None, false);
                    app.mach_sel = id;
                    app.machine_edited();
                    ui.close_menu();
                }
                let sel_name = app.machines.resolve(&app.mach_sel).name.clone();
                if ui.button(tr_f("Copy of \"{name}\"", &[("name", &sel_name)])).clicked() {
                    let sel = app.mach_sel.clone();
                    let id = app.machines.add(Some(&sel), true);
                    app.mach_sel = id;
                    app.machine_edited();
                    ui.close_menu();
                }
                ui.menu_button(tr("From the catalogue"), |ui| {
                    ui.style_mut().wrap = Some(false);
                    ui.set_min_width(180.0);
                    for maker in putiacnc_core::setup::makers() {
                        ui.menu_button(maker, |ui| {
                            ui.style_mut().wrap = Some(false);
                            for c in putiacnc_core::setup::catalog().iter().filter(|c| c.maker == maker) {
                                if ui.button(&c.model).on_hover_text(format!("{} × {} × {} mm", c.x, c.y, c.z)).clicked() {
                                    let mut ms = c.setup();
                                    ms.inches = app.imperial;
                                    let m = ms.into_machine();
                                    app.mach_sel = m.id.clone();
                                    app.machines.push_unique(m);
                                    app.machine_edited();
                                    ui.close_menu();
                                }
                            }
                        });
                    }
                }).response.on_hover_text(tr("A ready-made machine with the maker's published figures"));
                if ui.button(tr("From a file…")).on_hover_text(tr("A machine exported from PutiaCNC")).clicked() {
                    app.spawn_dialog(crate::app::DlgKind::MachImport, || rfd::FileDialog::new().add_filter(tr("Machine"), &[machs::EXTENSION, "json"]).pick_file());
                    ui.close_menu();
                }
                if ui.button(tr("From a Grbl $$ dump…")).on_hover_text(tr("Paste the settings a Grbl controller prints for $$: travel, top speeds, accelerations, spindle range")).clicked() {
                    app.grbl_paste = Some(String::new());
                    ui.close_menu();
                }
            });
            ui.add_space(12.0);
            if ui.button(tr("Export")).on_hover_text(tr("Save this machine to a file, with its own post when it has one")).clicked() {
                let fname = format!("{}.{}", app.machines.resolve(&app.mach_sel).name.chars().map(|c| if c.is_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect::<String>(), machs::EXTENSION);
                app.spawn_dialog(crate::app::DlgKind::MachExport, move || rfd::FileDialog::new().add_filter(tr("Machine"), &[machs::EXTENSION]).set_file_name(fname).save_file());
            }
            if ui.button(tr("Delete")).on_hover_text(tr("Delete this machine")).clicked() {
                if app.machines.list.len() < 2 { app.mach_msg = tr("Keep at least one machine.").into(); } else { app.confirm_mach_del = true; }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            egui::ComboBox::from_id_source("mspd").width(crate::widgets::combo_fit(ui, &putiacnc_core::toollib::SPEED_UNITS.iter().map(|(n, _)| *n).collect::<Vec<_>>()).max(90.0)).selected_text(sname).show_ui(ui, |ui| {
                let slot = app.tool_speed_slot();
                for (i, (n, _)) in SPEED_UNITS.iter().enumerate() { ui.selectable_value(slot, i, *n); }
            });
            ui.label(tr("Speeds in"));
            ui.add_space(8.0);
            let (c, _) = crate::zoomcard::seg2(ui, ["mm", "in"], ["", ""], app.disp_in as usize);
            if let Some(i) = c { app.disp_in = i == 1; }
            ui.label(tr("Lengths in"));
        });
    });

}

fn list(ui: &mut Ui, app: &mut App, h: f32) {
    let used = app.project.data.machine.as_ref().map(|m| m.id.clone()).unwrap_or_default();
    let mut pick: Option<String> = None;
    egui::ScrollArea::vertical().id_source("machlist").max_height(h).auto_shrink([false, false]).show_following(ui, |ui| {
        for m in &app.machines.list {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), Sense::click());
            let sel = m.id == app.mach_sel;
            let vis = ui.visuals().clone();
            if sel { ui.painter().rect_filled(rect, 6.0, vis.selection.bg_fill); }
            else if resp.hovered() { ui.painter().rect_filled(rect, 6.0, vis.widgets.hovered.bg_fill); }
            let col = if sel { Color32::WHITE } else { vis.text_color() };
            let font = egui::TextStyle::Body.resolve(ui.style());
            let tag = if m.id == used { tr("in use") } else { "" };
            let gt = ui.painter().layout_no_wrap(tag.to_string(), font.clone(), col.gamma_multiply(0.7));
            let gn = ui.painter().layout_no_wrap(m.name.clone(), font, col);
            let clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x - gt.size().x - 12.0, rect.max.y)));
            clip.galley(egui::pos2(rect.min.x + 10.0, rect.center().y - gn.size().y / 2.0), gn, col);
            ui.painter().galley(egui::pos2(rect.max.x - gt.size().x - 8.0, rect.center().y - gt.size().y / 2.0), gt, col);
            if resp.clicked() { pick = Some(m.id.clone()); }
        }
    });
    if let Some(id) = pick { app.mach_sel = id; app.confirm_mach_del = false; app.mach_msg.clear(); }
}

fn form(ui: &mut Ui, app: &mut App) {
    let uname = if app.disp_in { "in" } else { "mm" };
    let k = if app.disp_in { 25.4 } else { 1.0 };
    let (sname, sfac) = app.tool_speed();
    let Some(mut m) = app.machines.get(&app.mach_sel).cloned() else { return };
    let mut changed = false;

    // compact fixed layout: two label + field pairs side by side
    let (lw, fw) = (178.0_f32, 100.0_f32);
    let sp = 8.0_f32;
    let gap = 20.0_f32;
    let aw = 2.0 * (lw + fw) + gap + 4.0 * sp;
    let spacer = |ui: &mut Ui| { ui.allocate_exact_size(egui::vec2(gap, 1.0), Sense::hover()); };
    // The right edge of the form's last column, measured where the limit fields end (below, last frame's value until they are drawn):
    // what sits flush right on a row above them lines up with those fields, whatever the grids' own column widths come to.
    let edge_id = egui::Id::new("mach_form_right_edge");
    let edge: Option<f32> = ui.ctx().data(|d| d.get_temp(edge_id));
    // The three controls at the right end of a row (Time correction, Line numbers, Copy test lines) stop a little short of that edge,
    // so they do not crowd the scroll bar; the window keeps its size.
    const RIGHT_MARGIN: f32 = 20.0;
    let flush_right = |cell: egui::Rect, w: f32| {
        let right = edge.unwrap_or(cell.right()) - RIGHT_MARGIN;
        egui::Rect::from_min_max(egui::pos2(right - w, cell.top()), egui::pos2(right, cell.bottom()))
    };

    egui::Grid::new("mach_name").num_columns(2).spacing([sp, 8.0]).show(ui, |ui| {
        rlabel(ui, lw, tr("Name"));
        let r = ui.add(egui::TextEdit::singleline(&mut m.name).desired_width(aw - lw - sp + 8.0).char_limit(60));
        changed |= r.changed();
        // two machines never share a name: a taken one gets a number when the field is left
        let taken = app.machines.list.iter().any(|o| o.id != m.id && o.name == m.name.trim());
        if r.lost_focus() && (taken || m.name.trim().is_empty() || m.name != m.name.trim()) { m.name = app.machines.unique_name(&m.name, Some(&m.id)); changed = true; }
        ui.end_row();
        if taken && r.has_focus() { ui.label(""); ui.colored_label(ui.visuals().warn_fg_color, tr("Another machine has this name: a number is added when you leave the field.")); ui.end_row(); }
    });
    ui.add_space(2.0);
    egui::Grid::new("mach_perf").num_columns(5).spacing([sp, 8.0]).show(ui, |ui| {
        rlabel(ui, lw, tr_f("Rapid rate ({unit})", &[("unit", &sname)]));
        let mut r = m.rapid / sfac;
        if crate::widgets::num_kind(ui, [fw, 22.0], &mut r, 0.01, 1.0e6, 10.0 / sfac, 3, "", crate::widgets::NumberKind::Feed(sfac)).tip(tr("How fast the machine travels in its rapid (G0) moves. Used for the time estimate and the playback only: the G-code does not carry it, the controller moves at its own rapid speed.")).changed() { m.rapid = (r * sfac).max(1.0); changed = true; }
        spacer(ui);
        // the whole control (label and box) sits flush with the right edge, like the checkbox and the button below
        ui.allocate_exact_size(egui::vec2(lw, 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
        let mut c = ui.child_ui(flush_right(cell, 60.0 + 8.0 + lw), Layout::right_to_left(Align::Center));
        let tip = tr("Multiplies the estimated time to account for acceleration and corners");
        changed |= crate::widgets::num(&mut c, [60.0, 22.0], &mut m.tsc, 0.1, 100.0, 0.01, 2, "").tip(tip).changed();
        c.add_space(8.0 - c.spacing().item_spacing.x);
        c.add(egui::Label::new(tr("Time correction ×")).wrap(false)).tip(tip);
        ui.end_row();
        // the acceleration model: 0 leaves it off (the time is then length / feed times the correction)
        rlabel(ui, lw, tr("Acceleration (mm/s²)"));
        let mut acc = m.accel.unwrap_or(0.0);
        let atip = tr("How fast the machine speeds up and slows down (Grbl's $120 to $122). With a value here the time estimate and the playback account for the ramps and the corners; leave 0 to use the plain length / feed times the correction.");
        if crate::widgets::num(ui, [fw, 22.0], &mut acc, 0.0, 100_000.0, 10.0, 0, "").tip(atip).changed() {
            // the correction was standing in for the ramps and corners: it goes back to 1 when they are modelled
            if m.accel.is_none() && acc > 0.0 && m.tsc > 1.0 { m.tsc = 1.0; }
            m.accel = if acc > 0.0 { Some(acc) } else { None };
            changed = true;
        }
        spacer(ui);
        ui.allocate_exact_size(egui::vec2(lw, 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
        let mut c = ui.child_ui(flush_right(cell, 60.0 + 8.0 + lw), Layout::right_to_left(Align::Center));
        let jtip = tr("How closely the path may cut a corner off (Grbl's $11, 0.01 mm by default): the larger it is, the faster corners are taken. Used with the acceleration.");
        let mut jd = m.junction.unwrap_or(putiacnc_core::motion::DEFAULT_JUNCTION);
        c.add_enabled_ui(m.accel.is_some(), |c| {
            if crate::widgets::num(c, [60.0, 22.0], &mut jd, 0.001, 10.0, 0.005, 3, "").tip(jtip).changed() { m.junction = Some(jd); changed = true; }
        });
        c.add_space(8.0 - c.spacing().item_spacing.x);
        c.add(egui::Label::new(tr("Corner deviation (mm)")).wrap(false)).tip(jtip);
        ui.end_row();
        // Y and Z can differ from X (Z is usually the slowest); 0 = the same as the first value
        let ztip = tr("Grbl's $121 (Y) and $122 (Z) where they differ from the first value: Z is often much slower than X and Y, and it decides how fast the machine plunges and ramps. 0 = the same as the first.");
        rlabel(ui, lw, tr("Acceleration Y (mm/s²)"));
        let mut ay = m.accel_y.unwrap_or(0.0);
        ui.add_enabled_ui(m.accel.is_some(), |ui| {
            if crate::widgets::num(ui, [fw, 22.0], &mut ay, 0.0, 100_000.0, 10.0, 0, "").tip(ztip).changed() { m.accel_y = if ay > 0.0 { Some(ay) } else { None }; changed = true; }
        });
        spacer(ui);
        ui.allocate_exact_size(egui::vec2(lw, 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
        let mut c = ui.child_ui(flush_right(cell, 60.0 + 8.0 + lw), Layout::right_to_left(Align::Center));
        let mut az = m.accel_z.unwrap_or(0.0);
        c.add_enabled_ui(m.accel.is_some(), |c| {
            if crate::widgets::num(c, [60.0, 22.0], &mut az, 0.0, 100_000.0, 10.0, 0, "").tip(ztip).changed() { m.accel_z = if az > 0.0 { Some(az) } else { None }; changed = true; }
        });
        c.add_space(8.0 - c.spacing().item_spacing.x);
        c.add(egui::Label::new(tr("Acceleration Z (mm/s²)")).wrap(false)).tip(ztip);
        ui.end_row();
        // the top speed of each axis (Grbl's $110 to $112): 0 = no limit; Y and Z follow X where they are 0
        let rtip = tr("The fastest each axis can go (Grbl's $110 to $112). The time estimate holds every move down to what its slowest axis allows, and a note says when a cut is asked to go faster. 0 = no limit; Y and Z follow X where they are 0.");
        rlabel(ui, lw, tr_f("Top speed X ({unit})", &[("unit", &sname)]));
        let mut rx = m.rate.unwrap_or(0.0) / sfac;
        if crate::widgets::num(ui, [fw, 22.0], &mut rx, 0.0, 1.0e6, 10.0 / sfac, 3, "").tip(rtip).changed() { m.rate = if rx > 0.0 { Some(rx * sfac) } else { None }; changed = true; }
        spacer(ui);
        ui.allocate_exact_size(egui::vec2(lw, 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
        let mut c = ui.child_ui(flush_right(cell, 60.0 + 8.0 + lw), Layout::right_to_left(Align::Center));
        let mut ry = m.rate_y.unwrap_or(0.0) / sfac;
        if crate::widgets::num(&mut c, [60.0, 22.0], &mut ry, 0.0, 1.0e6, 10.0 / sfac, 3, "").tip(rtip).changed() { m.rate_y = if ry > 0.0 { Some(ry * sfac) } else { None }; changed = true; }
        c.add_space(8.0 - c.spacing().item_spacing.x);
        c.add(egui::Label::new(tr_f("Top speed Y ({unit})", &[("unit", &sname)])).wrap(false)).tip(rtip);
        ui.end_row();
        rlabel(ui, lw, tr_f("Top speed Z ({unit})", &[("unit", &sname)]));
        let mut rz = m.rate_z.unwrap_or(0.0) / sfac;
        if crate::widgets::num(ui, [fw, 22.0], &mut rz, 0.0, 1.0e6, 10.0 / sfac, 3, "").tip(rtip).changed() { m.rate_z = if rz > 0.0 { Some(rz * sfac) } else { None }; changed = true; }
        ui.end_row();
    });
    ui.add_space(2.0);
    egui::Grid::new("mach_gcode").num_columns(5).spacing([sp, 8.0]).show(ui, |ui| {
        rlabel(ui, lw, tr("G-code output for"));
        // the machine's own post (a folder with post.toml) is a choice too, named by its manifest
        let own_name = m.post_package.as_ref().map(|p| putiacnc_core::post::machine::load_package(p).map(|k| { use putiacnc_core::post::Post; k.name().to_string() }).unwrap_or_else(|_| tr("its own post (does not load)").to_string()));
        let local = putiacnc_core::post::machine::choice(m.post.as_deref()) == putiacnc_core::post::machine::PostChoice::Local;
        let own_label = own_name.as_ref().map(|n| tr_f("{name} (this machine's own post)", &[("name", n)]));
        let cur: String = if local { own_label.clone().unwrap_or_else(|| tr("its own post (no post.toml)").to_string()) } else { putiacnc_core::model::dialect_name(m.post.as_deref().unwrap_or("")).to_string() };
        // both dropdowns of this block share one width that holds the longest choice
        let gw = crate::widgets::combo_fit(ui, &["GRBL", "grblHAL", "FluidNC", tr("Mach3 / LinuxCNC"), tr("Marlin (no spindle control)"), "mm", tr("inches")]).max(fw);
        egui::ComboBox::from_id_source("mach_post").width(gw).selected_text(cur.clone()).show_ui(ui, |ui| {
            for (id, name) in putiacnc_core::model::DIALECTS {
                let tip = match id {
                    "mach" => tr("Tool changes as T1 M6 (the controller asks you to swap the tool), a safe-start line, G54 and M30 at the end"),
                    "marlin" => tr("Motion only: no M3 or M5 and no G54. The program stops (M0 with a message) for you to start and stop the spindle by hand, has no M2 or M30 at the end, and the zero is wherever you set it with G92"),
                    "grblhal" | "fluidnc" => tr("Written like GRBL for now; the name is kept with the machine and shown in the G-code's first line"),
                    _ => tr("Tool changes as M0 with a message, G54 in the header and M2 at the end"),
                };
                if ui.selectable_label(!local && cur == name, name).tip(tip).clicked() { m.post = Some(putiacnc_core::post::builtin_ref(id)); changed = true; }
            }
            if let Some(own) = &own_label {
                if ui.selectable_label(local, own.as_str()).tip(tr("The post package in this machine's folder (post.toml): edit it there")).clicked() { m.post = Some("local".into()); changed = true; }
            }
        });
        ui.end_row();
        rlabel(ui, lw, tr("G-code units"));
        let in_now = m.inches.unwrap_or(false);
        let (c, combo_resp) = crate::zoomcard::seg2(ui, ["mm", tr("inches")], ["", tr("A project that uses this machine writes its G-code in inches")], in_now as usize);
        if let Some(i) = c { m.inches = Some(i == 1); changed = true; }
        // the code sits after the dropdown without taking any room from the grid, so the columns never move
        ui.painter().text(egui::pos2(combo_resp.rect.right() + 6.0, combo_resp.rect.center().y), egui::Align2::LEFT_CENTER,
            if in_now { "(G20)" } else { "(G21)" }, egui::TextStyle::Small.resolve(ui.style()), ui.visuals().weak_text_color());
        spacer(ui);
        // right-aligned to the edge of the panel: the cell keeps the width of a field and the text reaches out to the left of it
        // the dropdown above makes the second column wider than a field; this empty label gives that much back, so the grid keeps its width
        ui.allocate_exact_size(egui::vec2(lw - (gw - fw).max(0.0), 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
            let mut c = ui.child_ui(flush_right(cell, 150.0), Layout::right_to_left(Align::Center));
        // a property of the machine's post (`line_numbers`): greyed out when the post has none
        let has_nb = machs::bool_prop(&m, LINE_NUMBERS);
        let mut nb = has_nb.unwrap_or(false);
        let nb_tip = tr("Number the G-code lines (N10, N20…), for controllers that want them");
        c.add_enabled_ui(has_nb.is_some(), |c| {
            if crate::widgets::check(c, &mut nb, "").tip(nb_tip).changed() { machs::set_prop(&mut m, LINE_NUMBERS, PropValue::Bool(nb)); changed = true; }
        });
        c.add(egui::Label::new(tr("Line numbers")).wrap(false)).tip(nb_tip);
        ui.end_row();
        rlabel(ui, lw, tr_f("Safe Z ({unit})", &[("unit", &uname)]));
        let mut sz = m.safe.unwrap_or(5.0) / k;
        if crate::widgets::num(ui, [fw, 22.0], &mut sz, 0.1 / k, 200.0 / k, 0.5 / k, 3, "").tip(tr("Height above the stock where the tool travels between cuts")).changed() { m.safe = Some((sz * k).clamp(0.1, 200.0)); changed = true; }
        ui.end_row();
        rlabel(ui, lw, tr("Spindle wait (s)"));
        let mut sw = m.spin_up_s();
        if crate::widgets::num(ui, [fw, 22.0], &mut sw, 0.0, 60.0, 0.5, 1, "").tip(tr("How long the program waits after the spindle starts or changes speed before the tool touches anything. 0 = no wait.")).changed() { m.spin_up = Some(sw.clamp(0.0, 60.0)); changed = true; }
        ui.end_row();
        rlabel(ui, lw, tr("Tool holder"));
        let holder_tip = tr("Off by default. When on, give the holder's diameter here and each tool's stick-out in the tool manager: the warnings and the 3D preview then check the holder against the clamps and draw it.");
        let hr = crate::widgets::check(ui, &mut m.holder_on, "").tip(holder_tip);
        if hr.changed() { changed = true; }
        // the words sit after the box without taking any room from the grid, so the columns never move
        let words = ui.painter().text(egui::pos2(hr.rect.right() + 6.0, hr.rect.center().y), egui::Align2::LEFT_CENTER, tr("Check it against the clamps"), egui::TextStyle::Body.resolve(ui.style()), ui.visuals().text_color());
        crate::widgets::tip_rect(ui, words, "holder words", holder_tip);
        ui.end_row();
        if m.holder_on {
            rlabel(ui, lw, tr_f("Holder dia. ({unit})", &[("unit", &uname)]));
            let mut hd = m.holder.unwrap_or(0.0) / k;
            if crate::widgets::num(ui, [fw, 22.0], &mut hd, 0.0, 1000.0 / k, 0.5 / k, 3, "").tip(tr("Diameter of the collet nut or spindle nose, whatever hangs lowest. 0 = not known: not checked.")).changed() { m.holder = if hd > 0.0 { Some((hd * k).min(1000.0)) } else { None }; changed = true; }
            ui.end_row();
        }
        rlabel(ui, lw, tr("Arcs (G2/G3)"));
        let has_ar = machs::bool_prop(&m, ARCS);
        let mut ar = has_ar.unwrap_or(false);
        ui.add_enabled_ui(has_ar.is_some(), |ui| {
            if crate::widgets::check(ui, &mut ar, "").tip(tr("Write circles and rounded corners as G2/G3 arcs: much shorter files. Grbl, Mach3 and LinuxCNC support them; check yours with the test lines first.")).changed() { machs::set_prop(&mut m, ARCS, PropValue::Bool(ar)); changed = true; }
        });
        spacer(ui);
        // the dropdown above makes the second column wider than a field; this empty label gives that much back, so the grid keeps its width
        ui.allocate_exact_size(egui::vec2(lw - (gw - fw).max(0.0), 22.0), Sense::hover());
        let (cell, _) = ui.allocate_exact_size(egui::vec2(fw, 22.0), Sense::hover());
        let mut c = ui.child_ui(flush_right(cell, 160.0), Layout::right_to_left(Align::Center));
        if c.button(tr("Copy test lines")).tip(tr("A half circle to send with the spindle off and the tool well above the work. If the machine draws it, it supports arcs.")).clicked() {
            c.ctx().output_mut(|o| o.copied_text = "G21 G90 G17\nG0 X0 Y0\nG2 X10 Y0 I5 J0 F300\n".into());
            app.mach_msg = tr("Test lines copied. Send them with the spindle off and the tool well above the work: a half circle means arcs work, a straight move or an error means they don't.").into();
        }
        ui.end_row();
    });
    ui.add_space(10.0);
    ui.weak(tr("Limits (0 = no limit). A tool that asks for more is held to the limit in the G-code, with a warning."));
    ui.add_space(4.0);
    let limits = egui::Grid::new("mach_limits").num_columns(5).spacing([sp, 8.0]).show(ui, |ui| {
        let lim = |ui: &mut Ui, v: &mut Option<f64>, f: f64, max: f64, step: f64, kind: crate::widgets::NumberKind| -> bool {
            let mut d = v.unwrap_or(0.0) / f;
            let ch = crate::widgets::num_kind(ui, [fw, 22.0], &mut d, 0.0, max / f, step / f, 3, "",kind).tip(tr("0 = no limit")).changed();
            if ch { *v = if d > 0.0 { Some(d * f) } else { None }; }
            ch
        };
        rlabel(ui, lw, tr("Spindle min (rpm)"));
        changed |= lim(ui, &mut m.rpm_min, 1.0, 200000.0, 100.0,crate::widgets::NumberKind::Rpm);
        spacer(ui);
        rlabel(ui, lw, tr("Spindle max (rpm)"));
        changed |= lim(ui, &mut m.rpm_max, 1.0, 200000.0, 100.0,crate::widgets::NumberKind::Rpm);
        ui.end_row();
        rlabel(ui, lw, tr_f("Max feed ({unit})", &[("unit", &sname)]));
        changed |= lim(ui, &mut m.feed_max, sfac, 1.0e6, 10.0,crate::widgets::NumberKind::Feed(sfac));
        spacer(ui);
        rlabel(ui, lw, tr_f("Max plunge ({unit})", &[("unit", &sname)]));
        changed |= lim(ui, &mut m.plunge_max, sfac, 1.0e6, 10.0,crate::widgets::NumberKind::Feed(sfac));
        ui.end_row();
    });
    // remember where the last column ends; the rows above use it from the next frame on (one more frame if it moved)
    let right = limits.response.rect.right();
    if edge.is_none_or(|e| (e - right).abs() > 0.5) { ui.ctx().data_mut(|d| d.insert_temp(edge_id, right)); ui.ctx().request_repaint(); }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        rlabel(ui, lw, tr("Rigidity"));
        let cur = putiacnc_core::feeds::RIGIDITY.iter().find(|r| r.0 == m.rigid).map(|r| tr(r.1)).unwrap_or(tr(putiacnc_core::feeds::RIGIDITY[0].1));
        egui::ComboBox::from_id_source("mach_rigid").selected_text(cur).show_ui(ui, |ui| {
            for (k, l) in putiacnc_core::feeds::RIGIDITY { if ui.selectable_label(m.rigid == k || (m.rigid.is_empty() && k == "light"), tr(l)).clicked() { m.rigid = if k == "light" { String::new() } else { k.into() }; changed = true; } }
        }).response.on_hover_text(tr("How stiff the machine is: the feeds and speeds suggestion takes heavier chips and deeper cuts from a stiffer one. Start with light unless you know better"));
    });
    ui.add_space(10.0);
    ui.weak(tr("Max size of operation (work area)"));
    ui.add_space(4.0);
    egui::Grid::new("mach_area").num_columns(5).spacing([sp, 8.0]).show(ui, |ui| {
        for (i, (lab, v)) in [("X", &mut m.x), ("Y", &mut m.y), ("Z", &mut m.z)].into_iter().enumerate() {
            rlabel(ui, lw, format!("{lab} ({uname})"));
            let mut d = *v / k;
            if crate::widgets::num(ui, [fw, 22.0], &mut d, 0.1 / k, 100000.0 / k, 1.0 / k, 3, "").changed() { *v = (d * k).max(1.0); changed = true; }
            if i % 2 == 0 { spacer(ui); } else { ui.end_row(); }
        }
    });
    ui.add_space(8.0);
    egui::Grid::new("mach_notes").num_columns(2).spacing([sp, 8.0]).show(ui, |ui| {
        rlabel(ui, lw, tr("Notes"));
        changed |= ui.add(egui::TextEdit::multiline(&mut m.notes).desired_rows(3).desired_width(aw - lw - sp + 8.0)).changed(); ui.end_row();
    });
    ui.add_space(8.0);
    ui.weak(tr("Your own G-code"));
    ui.add_space(4.0);
    egui::Grid::new("mach_code").num_columns(2).spacing([sp, 8.0]).show(ui, |ui| {
        // properties of the machine's post (`start_code`, `end_code`): greyed out when the post has none
        for (lab, tip, key) in [
            (tr("Start"), tr("Written after the setup lines (units, absolute mode, work offset) and before the first tool is chosen: a warm-up, a probe, an M-code. One command per line."), START_CODE),
            (tr("End"), tr("Written at the very end, after the spindle stops and the tool returns to X0 Y0, just before the program ends: park the tool, switch on a dust shoe or light. One command per line."), END_CODE),
        ] {
            rlabel(ui, lw, lab);
            let has = machs::text_prop(&m, key);
            let mut s = has.clone().unwrap_or_default();
            let r = ui.add_enabled(has.is_some(), egui::TextEdit::multiline(&mut s).code_editor().desired_rows(3).desired_width(aw - lw - sp + 8.0).hint_text(if key == START_CODE { "e.g. M3 S8000" } else { "e.g. G53 G0 X0 Y200" })).tip(tip);
            if r.changed() { machs::set_prop(&mut m, key, PropValue::Text(if s.trim().is_empty() { String::new() } else { s })); changed = true; }
            ui.end_row();
        }
    });
    ui.add_space(2.0);
    ui.add(egui::Label::new(egui::RichText::new(tr("Added as typed. The time estimate and the 3D preview ignore any moves in these lines.")).small().weak()).wrap(true));
    if changed {
        if let Some(slot) = app.machines.get_mut(&app.mach_sel) { *slot = m; }
        app.mach_msg.clear();
        app.machine_edited();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_local_project_warns_when_the_installed_machine_selected_a_builtin() {
        let mut a = App::new(None);
        let mut copy = putiacnc_core::model::Machine { id: "post-switch-warning".into(), name: "Shop".into(), post: Some("local".into()), ..Default::default() };
        copy.post_package = Some(putiacnc_core::model::PostPackage::new("machines/shop",
            [("post.toml".to_string(), putiacnc_core::post::Dialect::Grbl.source().to_string())].into()));
        let mut installed = copy.clone();
        installed.post = Some("builtin:mach".into());
        a.machines = machs::Machines { v: 1, def: installed.id.clone(), list: vec![installed] };
        a.project.data.machine = Some(copy);
        a.sync_machine();
        assert_eq!(a.project.data.post_name(), "Mach3 / LinuxCNC");
        assert_eq!(a.banner_level_now(), crate::app::Level::Warning);
        assert!(a.error.as_deref().is_some_and(|e| e.contains("another version of the post of \"Shop\"")));
    }

    #[test]
    fn switching_machine_switches_the_units_shown() {
        let mut a = App::new(None);
        let mm = a.machines.list[0].id.clone();
        a.machines.list[0].inches = Some(false);
        let id = a.machines.add(Some(&mm), true);
        a.machines.get_mut(&id).unwrap().inches = Some(true);
        a.set_machine(&id);
        assert!(a.disp_in && a.imperial, "an inch machine shows and writes inches");
        a.set_machine(&mm);
        assert!(!a.disp_in && !a.imperial);
    }

    #[test]
    fn the_machine_decides_the_post_its_properties_and_rack_of_the_project() {
        let mut a = App::new(None);
        a.open(&format!("{}/../tests/data/two_ops_toolchange.project.json", env!("CARGO_MANIFEST_DIR")));
        let id = a.project.data.machine.as_ref().unwrap().id.clone();
        assert!(a.machines.get(&id).is_some(), "the project's machine is in the list");
        // the dialect picker writes the post reference, the line-number switch a property: both reach the project's copy and the G-code
        let m = a.machines.get_mut(&id).unwrap();
        m.post = Some(putiacnc_core::post::builtin_ref("mach"));
        machs::set_prop(m, LINE_NUMBERS, PropValue::Bool(true));
        m.tool_table = vec![putiacnc_core::model::ToolSlot { tool_id: a.project.data.ops[0].p.tool.clone(), number: 9, length_offset: None }];
        a.machine_edited();
        let copy = a.project.data.machine.clone().unwrap();
        assert_eq!((copy.post.as_deref(), copy.post_props.get(LINE_NUMBERS), copy.tool_table.len()), (Some("builtin:mach"), Some(&PropValue::Bool(true)), 1));
        a.start_generation();
        a.finish_generation();
        let g = a.output.as_ref().unwrap().gcode();
        assert!(g.contains(" T9 M6 (Tool 9:") && g.starts_with("N10 "), "{}", g.lines().filter(|l| l.contains("M6")).collect::<Vec<_>>().join(" | "));
        assert_eq!(a.project.data.post_name(), "Mach3 / LinuxCNC");
        // the machine's own post: the project carries its files; back on a built-in, it carries none
        let m = a.machines.get_mut(&id).unwrap();
        m.post = Some("local".into());
        m.post_package = Some(putiacnc_core::model::PostPackage::new("machines/x", [("post.toml".to_string(), putiacnc_core::post::Dialect::Grbl.source().replace("name = \"GRBL\"", "name = \"Own\""))].into()));
        a.machine_edited();
        assert!(a.project.data.machine.as_ref().unwrap().post_package.is_some());
        a.start_generation();
        a.finish_generation();
        assert!(a.output.as_ref().unwrap().gcode().contains("(PutiaCNC - Own)"), "{:?}", a.gen_error);
        a.machines.get_mut(&id).unwrap().post = Some("builtin:grbl".into());
        a.machine_edited();
        assert!(a.project.data.machine.as_ref().unwrap().post_package.is_none());
    }
}
