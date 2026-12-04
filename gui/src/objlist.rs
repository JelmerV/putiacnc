//! The Objects section of the left panel: every shape, placed text and group by name, with a search box, an eye and a lock.
//! A click selects (Ctrl or Shift adds to the selection), a double click renames, and the pointer over a row shows the thing on the
//! canvas, so nothing has to be hunted for in the drawing. What a row is and how the search matches live in `putiacnc_core::objects`.
use crate::icons::{small_toggle_button, Icon};
use eframe::egui::{self, Ui};
use putiacnc_core::i18n::{tr, tr_f, tr_n};
use putiacnc_core::model::ProjectData;
use putiacnc_core::objects;
use std::collections::BTreeSet;

fn query_id() -> egui::Id { egui::Id::new("objects_query") }
fn rename_id() -> egui::Id { egui::Id::new("objects_rename") }
fn memo_id() -> egui::Id { egui::Id::new("objects_memo") }

#[derive(Clone)]
struct ObjListMemo {
    edit_ver: u64,
    query: String,
    rows: Vec<objects::Row>,
    shown: Vec<usize>,
    hidden_count: usize,
}

/// Asks the Objects section to start renaming the row of this shape (Rename… in the selection menu).
pub fn start_rename(ctx: &egui::Context, shape: u64) {
    ctx.data_mut(|d| d.insert_temp(rename_id(), (shape, None::<String>)));
    let mut folded = crate::widgets::sidebar_collapsed(ctx);
    folded.retain(|s| s != "objects");
    crate::widgets::set_sidebar_collapsed(ctx, folded);
}

/// The section. Hiding, locking and renaming change the project (`changed`); clicks change the selection.
pub fn section(ui: &mut Ui, d: &mut ProjectData, sel: &mut BTreeSet<u64>, edit_ver: u64, changed: &mut bool) {
    if d.loops.is_empty() && d.instances.is_empty() { return; }
    ui.separator();
    let mut query: String = ui.data(|x| x.get_temp(query_id())).unwrap_or_default();
    let cached: Option<std::sync::Arc<ObjListMemo>> = ui.data(|x| x.get_temp(memo_id()));
    let memo = match cached {
        Some(m) if m.edit_ver == edit_ver && m.query == query => m,
        Some(m) if m.edit_ver == edit_ver => {
            let shown: Vec<usize> = m.rows.iter().enumerate().filter(|(_, r)| objects::row_matches(d, r, &query)).map(|(i, _)| i).collect();
            let next = std::sync::Arc::new(ObjListMemo {
                edit_ver,
                query: query.clone(),
                rows: m.rows.clone(),
                shown,
                hidden_count: m.hidden_count,
            });
            ui.data_mut(|x| x.insert_temp(memo_id(), std::sync::Arc::clone(&next)));
            next
        }
        _ => {
            let rows = objects::rows(d);
            let hidden_count = rows.iter().filter(|r| r.hidden).count();
            let shown: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| objects::row_matches(d, r, &query)).map(|(i, _)| i).collect();
            let next = std::sync::Arc::new(ObjListMemo { edit_ver, query: query.clone(), rows, shown, hidden_count });
            ui.data_mut(|x| x.insert_temp(memo_id(), std::sync::Arc::clone(&next)));
            next
        }
    };
    // with Parts the list holds them too: the Part, a count of its instances, and each instance under it
    let title = if d.parts.is_empty() { tr_f("Objects ({n})", &[("n", &memo.rows.len())]) } else { tr_f("Objects & Parts ({n})", &[("n", &memo.rows.len())]) };
    if !crate::widgets::sidebar_header(ui, "objects", &title) { return; }
    let search = ui.add(egui::TextEdit::singleline(&mut query).hint_text(tr("Find by name, kind, operation or layer")).desired_width(f32::INFINITY));
    let memo = if search.changed() {
        ui.data_mut(|x| x.insert_temp(query_id(), query.clone()));
        let shown: Vec<usize> = memo.rows.iter().enumerate().filter(|(_, r)| objects::row_matches(d, r, &query)).map(|(i, _)| i).collect();
        let next = std::sync::Arc::new(ObjListMemo {
            edit_ver,
            query: query.clone(),
            rows: memo.rows.clone(),
            shown,
            hidden_count: memo.hidden_count,
        });
        ui.data_mut(|x| x.insert_temp(memo_id(), std::sync::Arc::clone(&next)));
        next
    } else {
        memo
    };
    if memo.shown.is_empty() { ui.weak(tr("No object matches the search.")); return; }
    // Enter in the search box selects everything it found
    if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !query.trim().is_empty() {
        *sel = memo.shown.iter().map(|&idx| &memo.rows[idx]).filter(|r| !r.hidden && !r.layer_hidden).flat_map(|r| r.shapes.iter().copied()).collect();
    }
    let mut hovered: Vec<u64> = Vec::new();
    let mut rename: Option<(u64, Option<String>)> = ui.data(|x| x.get_temp(rename_id()));
    let mut local_changed = false;
    // long drawings scroll inside the section, so the panel below stays in reach
    let row_h = ui.spacing().interact_size.y + 4.0;
    egui::ScrollArea::vertical().id_source("objects_scroll").max_height((row_h * 12.0).min(360.0)).auto_shrink([false, true]).show_rows(ui, row_h, memo.shown.len(), |ui, range| {
        for &idx in &memo.shown[range] {
            let row = &memo.rows[idx];
            let first = row.shapes[0];
            let selected = row.shapes.iter().all(|i| sel.contains(i));
            let fill = if selected { ui.visuals().selection.bg_fill.gamma_multiply(0.5) } else { egui::Color32::TRANSPARENT };
            let frame = egui::Frame::none().fill(fill).rounding(4.0).inner_margin(egui::Margin::symmetric(3.0, 1.0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let lock_tip = if row.layer_locked && !row.locked { tr("Locked by its layer or its imported drawing; unlock it there") }
                            else if row.locked { tr("Unlock this object") } else { tr("Lock this object: it cannot be moved or changed") };
                        if small_toggle_button(ui, Icon::Lock, row.locked || row.layer_locked, lock_tip).clicked() && !(row.layer_locked && !row.locked) {
                            local_changed |= objects::set_locked(d, &row.shapes, !row.locked);
                        }
                        if row.instance || row.part.is_some() {
                            let tip = if row.skipped { tr("Cut this instance again") } else { tr("Don't cut this instance: it stays in the drawing, greyed, and no operation cuts it") };
                            if small_toggle_button(ui, Icon::Scissors, row.skipped, tip).clicked() {
                                local_changed |= putiacnc_core::parts::set_skip(d, &row.shapes.iter().copied().collect(), !row.skipped);
                            }
                        }
                        let eye_tip = if row.layer_hidden && !row.hidden { tr("Hidden by its layer; show the layer to see it") }
                            else if row.hidden { tr("Show this object") } else { tr("Hide this object from the drawing. Operations still cut it.") };
                        if small_toggle_button(ui, if row.hidden || row.layer_hidden { Icon::EyeOff } else { Icon::Eye }, row.hidden || row.layer_hidden, eye_tip).clicked() && !(row.layer_hidden && !row.hidden) {
                            local_changed |= objects::set_hidden(d, &row.shapes, !row.hidden);
                            // a hidden object cannot stay selected: it could be moved without being seen
                            if !row.hidden { for i in &row.shapes { sel.remove(i); } }
                        }
                        let w = ui.available_width().max(60.0);
                        match &mut rename {
                            Some((at, buf)) if *at == first || row.shapes.contains(at) => {
                                let text = buf.get_or_insert_with(|| if row.named { row.label.clone() } else { String::new() });
                                let r = ui.add(egui::TextEdit::singleline(text).hint_text(row.label.as_str()).desired_width(w));
                                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                                let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
                                if cancel { rename = None; }
                                else if r.lost_focus() || away {
                                    local_changed |= match row.part { Some(p) => objects::rename_part(d, p, text.trim()), None => objects::set_name(d, &row.shapes, text.trim()) };
                                    rename = None;
                                }
                            }
                            _ => {
                                let r = ui.allocate_response(egui::vec2(w, ui.spacing().interact_size.y), egui::Sense::click());
                                let font = egui::TextStyle::Body.resolve(ui.style());
                                let ops: Vec<String> = row.ops.iter().filter_map(|id| objects::operation_name_of(d, *id)).collect();
                                let detail = if ops.is_empty() { row.kind.clone() } else { format!("{} · {}", row.kind, ops.join(", ")) };
                                let col = if row.hidden || row.layer_hidden || row.skipped { ui.visuals().weak_text_color() } else { ui.visuals().text_color() };
                                let mut job = egui::text::LayoutJob::default();
                                let name_font = if row.named { font.clone() } else { egui::FontId::new(font.size, font.family.clone()) };
                                job.append(&row.label, 0.0, egui::TextFormat { font_id: name_font, color: col, italics: !row.named, ..Default::default() });
                                job.append(&format!("  {detail}"), 0.0, egui::TextFormat { font_id: egui::FontId::new(font.size * 0.85, font.family.clone()), color: ui.visuals().weak_text_color(), ..Default::default() });
                                job.wrap = egui::text::TextWrapping { max_width: w - 6.0, max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                                let galley = ui.painter().layout_job(job);
                                ui.painter().with_clip_rect(r.rect).galley(egui::pos2(r.rect.left() + 3.0 + row.depth as f32 * 14.0, r.rect.center().y - galley.size().y / 2.0), galley, col);
                                if r.clicked() {
                                    // the click's own modifiers count too: a key released in the same frame as the click still applies
                                    let adds = |m: &egui::Modifiers| m.ctrl || m.command || m.shift;
                                    let add = ui.input(|i| adds(&i.modifiers) || i.events.iter().any(|e| matches!(e, egui::Event::PointerButton { modifiers, .. } if adds(modifiers))));
                                    let visible: Vec<u64> = if row.hidden || row.layer_hidden { vec![] } else { row.shapes.clone() };
                                    if add {
                                        if selected { for i in &row.shapes { sel.remove(i); } } else { sel.extend(visible); }
                                    } else { *sel = visible.into_iter().collect(); }
                                }
                                if r.double_clicked() { rename = Some((first, None)); }
                                let tip = if row.hidden || row.layer_hidden { tr("Hidden: show it to select it. Double-click to rename.") } else { tr("Click to select, Ctrl+click to add to the selection, double-click to rename.") };
                                r.on_hover_text(format!("{}\n{detail}\n{tip}", row.label));
                            }
                        }
                    });
                });
            });
            if frame.response.hovered() || ui.rect_contains_pointer(frame.response.rect) { hovered = row.shapes.clone(); }
        }
    });
    ui.data_mut(|x| match rename { Some(r) => x.insert_temp(rename_id(), r), None => x.remove::<(u64, Option<String>)>(rename_id()) });
    crate::hoverlink::loops(ui.ctx(), putiacnc_core::ids::positions(d, &hovered.into_iter().collect()));
    if memo.hidden_count > 0 {
        ui.horizontal(|ui| {
            ui.weak(tr_n(memo.hidden_count as u64, "{n} hidden object", "{n} hidden objects"));
            if ui.small_button(tr("Show all")).on_hover_text(tr("Show every object the object list hid (hidden layers stay hidden)")).clicked() {
                let all: Vec<u64> = d.loops.iter().map(|l| l.id).collect();
                local_changed |= objects::set_hidden(d, &all, false);
            }
        });
    }
    if local_changed {
        *changed = true;
        ui.data_mut(|x| x.remove::<std::sync::Arc<ObjListMemo>>(memo_id()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use putiacnc_core::shapes;

    fn run(ctx: &egui::Context, d: &mut ProjectData, sel: &mut BTreeSet<u64>, events: Vec<egui::Event>, time: f64) -> (bool, Vec<(String, egui::Pos2)>) {
        let mut changed = false;
        let out = ctx.run(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 700.0))), time: Some(time), events, ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| section(ui, d, sel, 0, &mut changed));
        });
        let mut text = Vec::new();
        for s in out.shapes { if let egui::Shape::Text(t) = s.shape { text.push((t.galley.text().to_string(), t.pos + egui::vec2(10.0, t.galley.size().y / 2.0))); } }
        (changed, text)
    }

    fn click(ctx: &egui::Context, d: &mut ProjectData, sel: &mut BTreeSet<u64>, starts: &str, t: &mut f64, mods: egui::Modifiers, double: bool) -> bool {
        let (_, text) = run(ctx, d, sel, vec![], *t);
        let pos = text.iter().find(|(s, _)| s.starts_with(starts)).unwrap_or_else(|| panic!("{starts} in {text:?}")).1;
        let mut changed = false;
        *t += 0.05;
        changed |= run(ctx, d, sel, vec![egui::Event::PointerMoved(pos)], *t).0;
        for _ in 0..if double { 2 } else { 1 } {
            for pressed in [true, false] {
                *t += 0.02;
                changed |= run(ctx, d, sel, vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: mods }], *t).0;
            }
        }
        changed
    }

    #[test]
    fn rows_select_and_rename_their_shapes() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0), shapes::new_circle([90.0, 10.0], 2.0, 0)];
        putiacnc_core::ids::normalize(&mut d);
        let ctx = egui::Context::default();
        let mut sel = BTreeSet::new();
        let mut t = 0.0;
        for _ in 0..2 { t += 0.1; run(&ctx, &mut d, &mut sel, vec![], t); }
        click(&ctx, &mut d, &mut sel, "Circle 2", &mut t, egui::Modifiers::NONE, false);
        assert_eq!(sel, [d.loops[2].id].into());
        click(&ctx, &mut d, &mut sel, "Rectangle 1", &mut t, egui::Modifiers::CTRL, false);
        assert_eq!(sel, [d.loops[0].id, d.loops[2].id].into(), "Ctrl+click adds");
        // double click, type a name, Enter
        t += 1.0;
        click(&ctx, &mut d, &mut sel, "Rectangle 1", &mut t, egui::Modifiers::NONE, true);
        t += 0.05;
        run(&ctx, &mut d, &mut sel, vec![], t);
        t += 0.05;
        run(&ctx, &mut d, &mut sel, vec![egui::Event::Text("Outer edge".into())], t);
        t += 0.05;
        let (changed, _) = run(&ctx, &mut d, &mut sel, vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }], t);
        assert!(changed);
        assert_eq!(d.loops[0].name, "Outer edge");
    }

    #[test]
    fn the_search_box_narrows_the_rows_and_enter_selects_them() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0), shapes::new_circle([90.0, 10.0], 2.0, 0)];
        putiacnc_core::ids::normalize(&mut d);
        objects::set_name(&mut d, &[1], "Mounting hole A");
        objects::set_name(&mut d, &[2], "Mounting hole B");
        let ctx = egui::Context::default();
        ctx.data_mut(|x| x.insert_temp(query_id(), "mounting".to_string()));
        let mut sel = BTreeSet::new();
        let (_, text) = run(&ctx, &mut d, &mut sel, vec![], 0.1);
        assert!(text.iter().any(|(s, _)| s.starts_with("Mounting hole A")));
        assert!(!text.iter().any(|(s, _)| s.starts_with("Rectangle 1")), "{text:?}");
    }

    #[test]
    fn parts_show_with_their_instances_and_the_scissors_skip_one() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0)];
        putiacnc_core::ids::normalize(&mut d);
        let all: BTreeSet<u64> = d.loops.iter().map(|l| l.id).collect();
        let a = putiacnc_core::parts::make_part(&mut d, &all, "Bracket").unwrap();
        let b = putiacnc_core::parts::duplicate_instance(&mut d, a, 120.0, 0.0).unwrap();
        let ctx = egui::Context::default();
        let mut sel = BTreeSet::new();
        let mut t = 0.0;
        let mut text = vec![];
        for _ in 0..2 { t += 0.1; text = run(&ctx, &mut d, &mut sel, vec![], t).1; }
        assert!(text.iter().any(|(s, _)| s.contains("Objects & Parts (3)")), "{text:?}");
        assert!(text.iter().any(|(s, _)| s.starts_with("Bracket  Part · 2 instances")), "{text:?}");
        click(&ctx, &mut d, &mut sel, "Bracket #2", &mut t, egui::Modifiers::NONE, false);
        assert_eq!(sel, [b].into(), "an instance row selects the instance");
        click(&ctx, &mut d, &mut sel, "Bracket  Part", &mut t, egui::Modifiers::NONE, false);
        assert_eq!(sel, [a, b].into(), "the Part row selects every instance");
    }
}
