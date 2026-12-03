//! The question before deleting shapes that operations cut: which operations lose them and how many shapes each keeps, with "Detach from
//! this operation" for each (the shapes stay, only that link goes) beside "Delete everywhere". Shapes no operation uses are deleted at once,
//! as before. Enter deletes, Esc keeps everything. What each operation loses is worked out in `putiacnc_core::deps`.
//! TEMP-UID-MIGRATION: one-line `usize` -> `u64` signature fix so the GUI compiles; revert with the selection migration.
use crate::app::App;
use eframe::egui;
use putiacnc_core::deps;
use putiacnc_core::i18n::{tr, tr_n};

impl App {
    /// Delete, as the Del key, the Edit menu and the selection's menu ask for it: asks first when operations use the shapes.
    pub fn request_delete(&mut self) {
        if self.doc.sel.is_empty() { return; }
        if deps::impact(&self.doc.project.data, &self.doc.sel).is_empty() { self.delete_selection(); } else { self.ui.delete_ask = Some(self.doc.sel.clone()); }
    }
}

pub enum DelAction {
    Detached,
    Delete,
}

pub fn window(ctx: &egui::Context, doc: &mut crate::app::Document, delete_ask: &mut Option<std::collections::BTreeSet<u64>>) -> Option<DelAction> {
    let asked = delete_ask.clone()?;
    // the question is about this selection: another one ends it
    if asked != doc.sel { *delete_ask = None; return None; }
    let impacts = deps::impact(&doc.project.data, &asked);
    let (enter, esc) = ctx.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, egui::Key::Enter), i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)));
    let mut detach: Option<i64> = None;
    let (mut delete, mut keep) = (enter, esc);
    let n = putiacnc_core::selection::unit_count(&doc.project.data, &asked);
    egui::Window::new("Delete shapes").frame(crate::csd::dialog_frame(ctx)).constrain_to(crate::csd::dialog_bounds(ctx)).title_bar(false).collapsible(false).movable(false).resizable(false)
        .pivot(egui::Align2::CENTER_CENTER).current_pos(ctx.screen_rect().center()).show(ctx, crate::csd::trapped(|ui| {
        ui.set_width(crate::csd::dialog_w(440.0));
        if crate::csd::dialog_header(ui, &tr_n(n as u64, "Delete {n} object?", "Delete {n} objects?"), true) { keep = true; }
        // what is about to go, by name
        let rows: Vec<String> = putiacnc_core::objects::rows(&doc.project.data).into_iter().filter(|r| r.shapes.iter().any(|i| asked.contains(i))).map(|r| r.label).collect();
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
    let mut act = None;
    if let Some(op) = detach {
        doc.hist.record(&doc.project.data);
        if deps::detach(&mut doc.project.data, &asked, op) { act = Some(DelAction::Detached); }
    }
    if delete { *delete_ask = None; return Some(DelAction::Delete); }
    if keep { *delete_ask = None; }
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use putiacnc_core::shapes;

    fn app() -> App {
        let mut a = App::new(None);
        a.doc.project.data.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0)];
        putiacnc_core::ids::normalize(&mut a.doc.project.data);
        a.doc.project.data.ops.clear();
        let ids: std::collections::BTreeSet<u64> = a.doc.project.data.loops.iter().map(|l| l.id).collect();
        shapes::add_operation(&mut a.doc.project.data, &ids, "outside");
        a
    }

    #[test]
    fn deleting_used_shapes_asks_first_and_detaching_keeps_them() {
        let mut a = app();
        let op = a.doc.project.data.act;
        let circle = a.doc.project.data.loops[1].id;
        a.doc.sel = [circle].into_iter().collect();
        a.request_delete();
        assert_eq!(a.doc.project.data.loops.len(), 2, "nothing deleted yet");
        assert_eq!(a.ui.delete_ask, Some(a.doc.sel.clone()));
        // detach instead: the circle stays, out of the profile, and the question then offers a plain delete
        a.doc.hist.record(&a.doc.project.data);
        assert!(deps::detach(&mut a.doc.project.data, &a.doc.sel, op));
        assert_eq!(a.doc.project.data.loops.len(), 2);
        assert!(!a.doc.project.data.loops.iter().find(|l| l.id == circle).unwrap().uses_operation(op));
        a.do_undo();
        assert!(a.doc.project.data.loops.iter().find(|l| l.id == circle).unwrap().uses_operation(op), "undo brings the link back");
        // a shape no operation uses goes at once
        a.ui.delete_ask = None;
        a.doc.project.data.loops.push(shapes::new_point([5.0, 5.0], 0));
        putiacnc_core::ids::normalize(&mut a.doc.project.data);
        let point = a.doc.project.data.loops[2].id;
        a.doc.sel = [point].into_iter().collect();
        a.request_delete();
        assert!(a.ui.delete_ask.is_none());
        assert_eq!(a.doc.project.data.loops.len(), 2);
    }

    #[test]
    fn enter_deletes_everywhere_and_escape_keeps_everything() {
        let ctx = egui::Context::default();
        let key = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let mut a = app();
        let rect = a.doc.project.data.loops[0].id;
        let circle = a.doc.project.data.loops[1].id;
        a.doc.sel = [circle].into_iter().collect();
        a.request_delete();
        let _ = ctx.run(egui::RawInput { events: vec![key(egui::Key::Escape)], ..Default::default() }, |ctx| {
            if let Some(DelAction::Delete) = window(ctx, &mut a.doc, &mut a.ui.delete_ask) { a.delete_selection(); }
        });
        assert!(a.ui.delete_ask.is_none());
        assert_eq!(a.doc.project.data.loops.len(), 2);
        assert_eq!(a.doc.sel, [circle].into_iter().collect::<std::collections::BTreeSet<u64>>(), "Esc keeps the selection and every shape");
        a.request_delete();
        let _ = ctx.run(egui::RawInput { events: vec![key(egui::Key::Enter)], ..Default::default() }, |ctx| {
            if let Some(DelAction::Delete) = window(ctx, &mut a.doc, &mut a.ui.delete_ask) { a.delete_selection(); }
        });
        assert_eq!(a.doc.project.data.loops.len(), 1);
        assert_eq!(a.doc.project.data.loops[0].id, rect, "Enter deletes the selected circle everywhere, the rectangle stays");
    }
}
