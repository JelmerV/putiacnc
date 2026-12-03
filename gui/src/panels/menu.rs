//! The menu bar.
use putiacnc_core::i18n::tr;
use super::*;
use crate::app::ToolWin;

/// The menus; returns where the last one ends, so the window title can keep clear of them.
pub fn menu_bar(ui: &mut Ui, app: &mut App) -> f32 {
    // a menu row that is always there to use (a row that can be greyed out is an `item_why`, which says why)
    fn item(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> bool { item_why(ui, label, shortcut, enabled, "") }
    // a menu row that says why it is greyed out
    fn item_why(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool, why: &str) -> bool {
        let r = ui.add_enabled(enabled, egui::Button::new(label).shortcut_text(shortcut)).on_disabled_hover_text(why);
        if r.clicked() { ui.close_menu(); true } else { false }
    }
    // a menu row that opens a submenu, greyed out (with why, if given) when it does not apply. Only the greyed row is wrapped in a ui of its
    // own: egui closes an open submenu when another row of the same menu is hovered, and it cannot see the other rows from inside such a
    // wrapper (the submenu then stayed open)
    fn sub(ui: &mut Ui, enabled: bool, label: &str, why: &str, add: impl FnOnce(&mut Ui)) {
        if enabled { ui.menu_button(label, |ui| { ui.style_mut().wrap = Some(false); add(ui); }); return; }
        let r = ui.add_enabled(false, egui::Button::new(label)).on_disabled_hover_text(why);
        let _ = r;
    }
    egui::menu::bar(ui, |ui| {
        // roomier, rounded menu buttons like a GNOME header bar (menu::bar sets tight defaults)
        {
            let st = ui.style_mut();
            st.spacing.button_padding = egui::vec2(12.0, 6.0);
            st.spacing.item_spacing.x = 4.0;
            st.spacing.interact_size.y = 32.0;
            let r = egui::Rounding::same(7.0);
            st.visuals.widgets.hovered.rounding = r;
            st.visuals.widgets.active.rounding = r;
            st.visuals.widgets.open.rounding = r;
            st.visuals.widgets.inactive.rounding = r;
        }
        ui.menu_button(tr("File"), |ui| {
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(200.0);
            if item(ui, tr("New project"), "Ctrl+N", true) { app.request(Action::New); }
            if item(ui, tr("Open project…"), "Ctrl+O", true) { app.open_dialog(); }
            let recent: Vec<String> = app.ui.prefs.recent.iter().filter(|p| std::path::Path::new(p.as_str()).is_file()).cloned().collect();
            sub(ui, !recent.is_empty(), tr("Open recent"), tr("No project opened yet: the projects you open are listed here"), |ui| {
                for p in &recent {
                    let path = std::path::Path::new(p);
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
                    let dir = path.parent().map(|d| d.display().to_string()).unwrap_or_default();
                    if ui.button(name).on_hover_text(dir).clicked() { app.request(Action::Open(p.clone())); ui.close_menu(); }
                }
                ui.separator();
                if ui.button(tr("Clear list")).clicked() { app.ui.prefs.recent.clear(); ui.close_menu(); }
            });
            ui.separator();
            if item(ui, tr("Import vectors…"), "Ctrl+I", true) { app.import_dialog(); }
            if item(ui, tr("Import bitmap…"), "", true) { app.import_bitmap_dialog(); }
            if item(ui, tr("Import 3D model…"), "", true) { app.import_model_dialog(); }
            ui.separator();
            if item(ui, tr("Save"), "Ctrl+S", true) { app.save(); }
            if item(ui, tr("Save as…"), "Ctrl+Shift+S", true) { app.save_as_dialog(); }
            if item_why(ui, tr("Compare with saved…"), "", crate::compareui::why_not(app).is_none(), crate::compareui::why_not(app).unwrap_or("")) { app.ui.win.compare = true; }
            ui.separator();
            let can_export = app.tp.state.output.is_some() || (!app.doc.data().ops.is_empty() && app.gen_stale());
            let no_export = putiacnc_core::why::toolpath(can_export, false, app.tp.state.gen_error.as_deref()).map(tr).unwrap_or("");
            if item_why(ui, tr("Export G-code…"), "Ctrl+E", can_export, no_export) { app.export_gcode_dialog(); }
            let no_sheet = putiacnc_core::why::toolpath(app.tp.state.output.is_some(), app.gen_stale(), app.tp.state.gen_error.as_deref()).map(tr).unwrap_or("");
            if item_why(ui, tr("Setup sheet…"), "", app.tp.state.output.is_some() && !app.gen_stale(), no_sheet) { app.setup_sheet_dialog(); }
            ui.separator();
            if item(ui, tr("Tool library…"), "", true) { app.ui.win.tools = true; }
            if item(ui, tr("Machines…"), "", true) { app.ui.win.machines = true; }
            if item_why(ui, tr("Recover autosave…"), "", !app.ui.recovery.candidates.is_empty(), tr("No recovery copy: nothing was left unsaved by an earlier session")) { app.ui.recovery.open = true; }
            if item(ui, tr("Import machine…"), "", true) { app.import_machine_dialog(); }
            if item(ui, tr("Export machine…"), "", true) { app.export_machine_dialog(); }
            if item(ui, tr("Preferences…"), "", true) { app.ui.win.prefs = true; }
            ui.separator();
            if item(ui, tr("Quit"), "Ctrl+Q", true) { app.request(Action::Quit); }
        });
        ui.menu_button(tr("Edit"), |ui| {
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(200.0);
            use crate::app::Scope;
            // the step's name is on the item: "Undo Resize rectangle"
            let undo = app.doc.history().next_label(app.doc.data(), Scope::All, true).map_or_else(|| tr("Undo").to_string(), |l| putiacnc_core::i18n::tr_f("Undo {step}", &[("step", &l)]));
            let redo = app.doc.history().next_label(app.doc.data(), Scope::All, false).map_or_else(|| tr("Redo").to_string(), |l| putiacnc_core::i18n::tr_f("Redo {step}", &[("step", &l)]));
            if item_why(ui, &undo, "Ctrl+Z", app.doc.history().can_undo(Scope::All), putiacnc_core::why::undo(false).map(tr).unwrap_or("")) { app.do_undo(); }
            if item_why(ui, &redo, "Ctrl+Shift+Z", app.doc.history().can_redo(Scope::All), putiacnc_core::why::redo(false).map(tr).unwrap_or("")) { app.do_redo(); }
            if item(ui, tr("History…"), "Ctrl+H", true) { app.ui.win.history = !app.ui.win.history; }
            ui.separator();
            if item(ui, tr("Select all"), "Ctrl+A", true) {
                let d = app.doc.data();
                app.doc.set_selection(d.loops.iter().filter(|l| !d.shape_hidden(l)).map(|l| l.id).collect());
            }
            let pick = putiacnc_core::why::selection(app.doc.data(), app.doc.selection()).map(tr).unwrap_or("");
            if item_why(ui, tr("Duplicate"), "Ctrl+D", !app.doc.selection().is_empty(), pick) { app.duplicate_selection(); }
            if item_why(ui, tr("Delete"), "Del", !app.doc.selection().is_empty(), pick) { app.request_delete(); }
            ui.separator();
            let d = app.doc.data();
            let (group_why, ungroup_why) = (putiacnc_core::why::group(d, app.doc.selection()).map(tr).unwrap_or(""), putiacnc_core::why::ungroup(d, app.doc.selection()).map(tr).unwrap_or(""));
            let can_group = putiacnc_core::selection::can_group(d, app.doc.selection());
            if item_why(ui, tr("Group"), "Ctrl+G", can_group, group_why) { app.group_selection(); }
            if item_why(ui, tr("Ungroup"), "Ctrl+Shift+G", app.sel_in_group(), ungroup_why) { app.ungroup_selection(); }
        });
        ui.menu_button(tr("Draw"), |ui| {
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(250.0);
            use crate::app::Mode;
            for (m, label, key) in [(Mode::Select, tr("Select / move"), "V"), (Mode::Node, tr("Edit points"), "N")] {
                if item(ui, label, key, true) { app.choose_tool(m); }
            }
            ui.separator();
            for (m, label, key) in [(Mode::Line, tr("Line / polyline"), "L"), (Mode::Rect, tr("Rectangle"), "R"), (Mode::Ellipse, tr("Ellipse / circle"), "E"), (Mode::Polygon, tr("Polygon / star"), "P"), (Mode::Point, tr("Drill point, bolt circle, grid"), "D"), (Mode::Text, tr("Text"), "T")] {
                if item(ui, label, key, true) { app.choose_tool(m); }
            }
            ui.separator();
            if item(ui, tr("Trim / extend"), "X", true) { app.choose_tool(Mode::Trim); }
            if item(ui, tr("Measure"), "M", true) { app.choose_tool(Mode::Measure); }
        });
        ui.menu_button(tr("Modify"), |ui| {
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(200.0);
            let some = !app.doc.selection().is_empty();
            let free = some && !app.sel_locked();
            let pick = tr("Select a shape first");
            // move and copy
            let why = if some { tr("The selection is locked: unlock it in the object list, its layer or its imported drawing") } else { pick };
            sub(ui, free, tr("Mirror"), why, |ui| {
                if item(ui, tr("Left to right"), "", true) { app.mirror_selection(true); }
                if item(ui, tr("Top to bottom"), "", true) { app.mirror_selection(false); }
            });
            sub(ui, free, tr("Rotate"), why, |ui| {
                if item(ui, tr("90° counter-clockwise"), "", true) { app.rotate_selection_by(90.0); }
                if item(ui, tr("90° clockwise"), "", true) { app.rotate_selection_by(-90.0); }
                if item(ui, tr("Any angle…"), "", true) { app.start_rotate(); }
            });
            if item_why(ui, tr("Align…"), "", free, if some { tr("This drawing is locked") } else { pick }) { app.open_tool_window(ToolWin::Align); }
            if item_why(ui, tr("Array and copy…"), "", some, pick) { app.open_tool_window(ToolWin::Array); }
            if item_why(ui, tr("Nest on the stock…"), "", some, pick) { app.open_tool_window(ToolWin::Nest); }
            ui.separator();
            // reshape
            if item_why(ui, tr("Offset…"), "", some, pick) { app.open_tool_window(ToolWin::Offset); }
            if item_why(ui, tr("Fillet and chamfer…"), "", app.selection_has_corners(), tr("Select a shape with corners (not a circle or an ellipse)")) { app.open_tool_window(ToolWin::Corners); }
            if item_why(ui, tr("Combine shapes…"), "", app.doc.selection().len() >= 2, putiacnc_core::why::combine(app.doc.data(), app.doc.selection()).map(tr).unwrap_or("")) { app.open_tool_window(ToolWin::Combine); }
            ui.separator();
            // joinery and tidy-up
            if item_why(ui, tr("Finger joint…"), "", app.selection_has_rect(), tr("Select a rectangle")) { app.open_tool_window(ToolWin::Fingers); }
            if item_why(ui, tr("Clean up drawing…"), "", !app.doc.data().loops.is_empty(), tr("The drawing is empty")) { app.open_tool_window(ToolWin::Clean); }
        });
        ui.menu_button(tr("Generate"), |ui| {
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(200.0);
            if item(ui, tr("Box with finger joints…"), "", true) { app.open_tool_window(ToolWin::Box); }
            if item_why(ui, tr("Relief from shapes…"), "", app.closed_selection() > 0, tr("Select one or more closed shapes")) { app.open_tool_window(ToolWin::Relief); }
            if item(ui, tr("Surface the stock…"), "", true) { app.open_tool_window(ToolWin::Surface); }
            ui.separator();
            ui.menu_button(tr("Sample projects"), |ui| {
                ui.style_mut().wrap = Some(false);
                if ui.button(tr("Name plate")).on_hover_text(tr("A plate with a recess and engraved lettering, made to fit your machine and tools; the Notes tab explains it")).clicked() { app.request(Action::Sample(putiacnc_core::sample::Kind::NamePlate)); ui.close_menu(); }
                if ui.button(tr("Finger-joint box")).on_hover_text(tr("The five plates of a small box with finger joints, laid out on your stock; the Notes tab explains it")).clicked() { app.request(Action::Sample(putiacnc_core::sample::Kind::Box)); ui.close_menu(); }
                if ui.button(tr("3D relief")).on_hover_text(tr("A six-petal rosette carved with roughing, finishing and detail tools, made to fit your machine and tools; the Notes tab explains it")).clicked() { app.request(Action::Sample(putiacnc_core::sample::Kind::Relief)); ui.close_menu(); }
                if ui.button(tr("Relief from shapes")).on_hover_text(tr("A cushion with a groove and a button, made from three closed shapes with Generate > Relief from shapes and carved as a 3D relief; the Notes tab explains it")).clicked() { app.request(Action::Sample(putiacnc_core::sample::Kind::ShapedRelief)); ui.close_menu(); }
                if ui.button(tr("Oval sign")).on_hover_text(tr("An oval plate with its name V-carved in the middle, text following the oval, a fine border and four holding tabs; needs a work area of about 260 x 170 mm; the Notes tab explains it")).clicked() { app.request(Action::Sample(putiacnc_core::sample::Kind::Oval)); ui.close_menu(); }
            });
        });
        ui.menu_button(tr("View"), |ui| {
            ui.style_mut().wrap = Some(false);
            // wide enough for the longest checkbox, so the shortcut of the action row sits at the real right edge
            ui.set_min_width(236.0);
            if item(ui, tr("Fit to stock"), "F", true) { match app.ui.view_tab { crate::view3d::ViewTab::Preview => app.canvas.fit3d_pending = true, crate::view3d::ViewTab::Split => { app.canvas.fit3d_pending = true; app.canvas.fit_pending = true; } _ => app.canvas.fit_pending = true } }
            ui.separator();
            crate::widgets::check(ui, &mut app.canvas.overlays.toolpath, tr("Toolpaths"));
            crate::widgets::check(ui, &mut app.canvas.overlays.rapids, tr("Rapid moves"));
            crate::widgets::check(ui, &mut app.canvas.overlays.badges, tr("Operation badges on shapes"));
            let mut guides=app.ui.prefs.alignment_guides.unwrap_or(true);if crate::widgets::check(ui,&mut guides,tr("Alignment guides and spacing")).changed(){app.ui.prefs.alignment_guides=Some(guides);}
            let mut cues=app.ui.prefs.show_cut_cues.unwrap_or(true);if crate::widgets::check(ui,&mut cues,tr("Cut direction and start markers")).changed(){app.ui.prefs.show_cut_cues=Some(cues);}
            ui.separator();
            crate::widgets::check(ui, &mut app.canvas.overlays.machine_area, tr("Machine work area"));
            crate::widgets::check(ui, &mut app.canvas.overlays.clamps, tr("Clamps"));
            ui.separator();
            crate::widgets::check(ui, &mut app.canvas.snap.grid_on, tr("Grid"));
            crate::widgets::check(ui, &mut app.canvas.overlays.rulers, tr("Rulers"));
            crate::widgets::check(ui, &mut app.canvas.overlays.axes, tr("Axes"));
            crate::widgets::check(ui, &mut app.canvas.overlays.open_ends, tr("Loose ends of open contours"));
            ui.separator();
            crate::widgets::check(ui, &mut app.ui.show_left, tr("Project panel"));
            crate::widgets::check(ui, &mut app.ui.show_right, tr("Operations / G-code panel"));
        });
        let help = ui.menu_button(tr("Help"), |ui| {
            if ui.add(egui::Button::new(tr("Command palette")).shortcut_text("Ctrl+K")).clicked(){app.ui.commands.open=true;ui.close_menu();}
            ui.style_mut().wrap = Some(false);
            ui.set_min_width(200.0);
            if ui.button(tr("Quick tour")).on_hover_text(tr("A two-minute look at where things are")).clicked() { app.ui.tour.start(); ui.close_menu(); }
            if ui.button(tr("Setup assistant…")).on_hover_text(tr("Set up a machine and a starter set of tools; nothing you have is deleted")).clicked() { app.ui.setup.start(false); ui.close_menu(); }
            ui.separator();
            if ui.add(egui::Button::new(tr("Keyboard shortcuts")).shortcut_text("F1")).clicked() { app.ui.win.shortcuts = true; ui.close_menu(); }
            ui.separator();
            if ui.button(tr("Check for updates…")).on_hover_text(tr("Asks GitHub for the latest release; nothing is contacted unless you ask")).clicked() { app.ui.updater.open = true; app.ui.updater.check(ui.ctx(), false); ui.close_menu(); }
            ui.separator();
            if ui.button(tr("About PutiaCNC…")).clicked() { app.ui.win.about = true; ui.close_menu(); }
        });
        // where the last menu ends (the bar itself takes the whole width)
        help.response.rect.right()
    }).inner
}
