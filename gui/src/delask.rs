//! The question before deleting shapes that operations cut: which operations lose them and how many shapes each keeps, with "Detach from
//! this operation" for each (the shapes stay, only that link goes) beside "Delete everywhere". Shapes no operation uses are deleted at once,
//! as before. Enter deletes, Esc keeps everything. What each operation loses is worked out in `putiacnc_core::deps`.
use crate::app::App;
use eframe::egui;
use putiacnc_core::deps;
use putiacnc_core::i18n::{tr, tr_n};

impl App {
    /// Delete, as the Del key, the Edit menu and the selection's menu ask for it: asks first when operations use the shapes.
    pub fn request_delete(&mut self) {
        if self.doc.sel.is_empty() { return; }
        if deps::impact(&self.doc.project.data, &self.doc.sel).is_empty() { self.delete_selection(); } else { self.delete_ask = Some(self.doc.sel.clone()); }
    }
}

pub fn window(ctx: &egui::Context, app: &mut App) {
    let Some(asked) = app.delete_ask.clone() else { return };
    // the question is about this selection: another one ends it
    if asked != app.doc.sel { app.delete_ask = None; return; }
    let impacts = deps::impact(&app.doc.project.data, &asked);
    let (enter, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    let mut detach: Option<i64> = None;
    let (mut delete, mut keep) = (enter, esc);
    let n = putiacnc_core::selection::unit_count(&app.doc.project.data, &asked);
    egui::Window::new("Delete shapes").frame(crate::csd::dialog_frame(ctx)).constrain_to(crate::csd::dialog_bounds(ctx)).title_bar(false).collapsible(false).movable(false).resizable(false)
        .pivot(egui::Align2::CENTER_CENTER).current_pos(ctx.screen_rect().center()).show(ctx, crate::csd::trapped(|ui| {
        ui.set_width(crate::csd::dialog_w(440.0));
        if crate::csd::dialog_header(ui, &tr_n(n as u64, "Delete {n} object?", "Delete {n} objects?"), true) { keep = true; }
        // what is about to go, by name
        let rows: Vec<String> = putiacnc_core::objects::rows(&app.doc.project.data).into_iter().filter(|r| r.shapes.iter().any(|i| asked.contains(i))).map(|r| r.label).collect();
        let shown = if rows.len() > 4 { format!("{}, …", rows[..4].join(", ")) } else { rows.join(", ") };
        ui.add(egui::Label::new(egui::RichText::new(shown).strong()).wrap(true));
        ui.add_space(4.0);
        if impacts.is_empty() {
            ui.label(tr("No operation uses them any more."));
        } else {
            ui.label(tr("These operations cut them:"));
            ui.add_space(2.0);
            let warn = crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode);
            egui::Grid::new("delete_impacts").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                for im in &impacts {
                    let text = im.text();
                    if im.emptied() { ui.colored_label(warn, format!("• {text}")); } else { ui.label(format!("• {text}")); }
                    if ui.button(tr("Detach from this operation")).on_hover_text(tr("Keep the shapes, but take them out of this operation only; other operations keep them")).clicked() { detach = Some(im.op); }
                    ui.end_row();
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let del = if impacts.is_empty() { tr("Delete") } else { tr("Delete everywhere") };
            if ui.add(egui::Button::new(del).fill(ui.visuals().selection.bg_fill)).on_hover_text(tr("Delete the shapes; every operation that used them loses them (Enter)")).clicked() { delete = true; }
            if ui.button(if impacts.is_empty() { tr("Keep them") } else { tr("Cancel") }).on_hover_text(tr("Delete nothing (Esc)")).clicked() { keep = true; }
        });
    }));
    if let Some(op) = detach {
        app.doc.hist.record(&app.doc.project.data);
        if deps::detach(&mut app.doc.project.data, &asked, op) { app.touch(); }
    }
    if delete { app.delete_ask = None; app.delete_selection(); }
    else if keep { app.delete_ask = None; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use putiacnc_core::shapes;

    fn app() -> App {
        let mut a = App::new(None);
        a.doc.project.data.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0)];
        a.doc.project.data.ops.clear();
        shapes::add_operation(&mut a.doc.project.data, &[0, 1].into_iter().collect(), "outside");
        a
    }

    #[test]
    fn deleting_used_shapes_asks_first_and_detaching_keeps_them() {
        let mut a = app();
        let op = a.doc.project.data.act;
        a.doc.sel = [1].into_iter().collect();
        a.request_delete();
        assert_eq!(a.doc.project.data.loops.len(), 2, "nothing deleted yet");
        assert_eq!(a.delete_ask, Some(a.doc.sel.clone()));
        // detach instead: the circle stays, out of the profile, and the question then offers a plain delete
        a.doc.hist.record(&a.doc.project.data);
        assert!(deps::detach(&mut a.doc.project.data, &a.doc.sel, op));
        assert_eq!(a.doc.project.data.loops.len(), 2);
        assert!(!a.doc.project.data.loops[1].uses_operation(op));
        a.do_undo();
        assert!(a.doc.project.data.loops[1].uses_operation(op), "undo brings the link back");
        // a shape no operation uses goes at once
        a.delete_ask = None;
        a.doc.project.data.loops.push(shapes::new_point([5.0, 5.0], 0));
        a.doc.sel = [2].into_iter().collect();
        a.request_delete();
        assert!(a.delete_ask.is_none());
        assert_eq!(a.doc.project.data.loops.len(), 2);
    }

    #[test]
    fn enter_deletes_everywhere_and_escape_keeps_everything() {
        let ctx = egui::Context::default();
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let mut a = app();
        a.doc.sel = [1].into_iter().collect();
        a.request_delete();
        let _ = ctx.run(egui::RawInput { events: vec![key(egui::Key::Escape)], ..Default::default() }, |ctx| window(ctx, &mut a));
        assert!(a.delete_ask.is_none());
        assert_eq!(a.doc.project.data.loops.len(), 2);
        a.request_delete();
        let _ = ctx.run(egui::RawInput { events: vec![key(egui::Key::Enter)], ..Default::default() }, |ctx| window(ctx, &mut a));
        assert_eq!(a.doc.project.data.loops.len(), 1);
    }
}
