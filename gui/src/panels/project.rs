//! The project panel: stock, imports, shapes and operations.
use putiacnc_core::i18n::{tr, tr_f, tr_n};
use crate::icons::small_toggle_button;
use crate::csd::ShowFollowing;
use crate::widgets::Tip;
use putiacnc_core::model::OpParams;
use putiacnc_core::opkind::{self, Card, Group, OpKind, PassCount, Setting};
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum GroupAct { Delete, EditText, ToOutlines, SetScale }

/// X, Y, width and height of an imported thing. Returns the new (x, y, width, height) when a field was edited.
/// `zero` is the XY zero of the stock: X and Y are shown (and typed) relative to it, like the rulers.
pub(super) fn placement_fields(ui: &mut Ui, key: egui::Id, b: [f64; 4], zero: (f64, f64), aspect_fixed: bool, locked: bool) -> Option<[f64; 4]> {
    let (mut x, mut y, mut w, mut hh) = (b[0] - zero.0, b[1] - zero.1, b[2] - b[0], b[3] - b[1]);
    let keep_id = key.with("keep");
    let mut keep = aspect_fixed || ui.data(|d| d.get_temp::<bool>(keep_id)).unwrap_or(true);
    let (mut moved, mut sized) = (false, false);
    let lw = tw(ui, tr("Width")).max(tw(ui, tr("Height"))) + 8.0;
    // two rows with fixed column widths (no Grid, whose columns follow what was drawn last frame): the number boxes shrink when the
    // labels are long (Italian), so the card never pushes the panel wider
    let sp = 6.0_f32;
    let uw = tw(ui, crate::widgets::len_unit(ui)).max(10.0);
    let room = ui.available_width() - 1.0; // what the card has, with or without the panel's scroll bar
    let fw = ((room - 2.0 * (lw + uw) - 5.0 * sp) / 2.0).max(30.0);
    // the length fields get INCH_EXTRA_W more in inches: take it off here so the card stays as wide
    let fw_shown = fw; // what the field really is wide
    let fw = if crate::widgets::inches(ui) { fw - crate::widgets::INCH_EXTRA_W } else { fw };
    let unit = crate::widgets::len_unit(ui);
    // room left over when the labels are short (English): it goes between the two pairs so the second pair sits where it does in Italian
    let extra = (room - 2.0 * (lw + uw + fw_shown) - 5.0 * sp).max(0.0);
    let h = ui.spacing().interact_size.y;
    crate::widgets::why_ui(ui.add_enabled_ui(!locked, |ui| {
        let unit_cell = |ui: &mut Ui| { ui.allocate_ui_with_layout(egui::vec2(uw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| { ui.weak(unit); }); };
        ui.spacing_mut().item_spacing = egui::vec2(sp, 6.0);
        ui.horizontal(|ui| {
            rlabel(ui, lw, "X"); moved |= dl_w(ui, fw, &mut x, -100000.0, 100000.0, ""); unit_cell(ui);
            ui.add_space(extra);
            rlabel(ui, lw, "Y"); moved |= dl_w(ui, fw, &mut y, -100000.0, 100000.0, ""); unit_cell(ui);
        });
        ui.horizontal(|ui| {
            rlabel(ui, lw, tr("Width"));
            if dl_w(ui, fw, &mut w, 0.1, 100000.0, "") { sized = true; if keep && b[2] - b[0] > 1e-9 { hh = w * (b[3] - b[1]) / (b[2] - b[0]); } }
            unit_cell(ui);
            ui.add_space(extra);
            rlabel(ui, lw, tr("Height"));
            if dl_w(ui, fw, &mut hh, 0.1, 100000.0, "") { sized = true; if keep && b[3] - b[1] > 1e-9 { w = hh * (b[2] - b[0]) / (b[3] - b[1]); } }
            unit_cell(ui);
        });
    }), locked.then(|| tr("The selection is locked: unlock it in the object list, its layer or its imported drawing")));
    if !aspect_fixed {
        ui.add_space(6.0);
        if crate::widgets::check_if(ui, !locked, &mut keep, tr("Keep proportions"), tr("The selection is locked: unlock it in the object list, its layer or its imported drawing")).changed() { ui.data_mut(|d| d.insert_temp(keep_id, keep)); }
    }
    if moved || sized { Some([x + zero.0, y + zero.1, w, hh]) } else { None }
}

/// The Spindle / Feed / Plunge / Stepover rows of a custom feeds block. A value that differs from the tool's turns blue (a lighter blue in
/// the dark theme) and shows the tool's value and a reset button; the others keep following the tool. Feeds are shown in the speed unit
/// `spd` (name, mm/min per unit) of the tool library window and stored in mm/min. Returns true when something changed.
#[allow(clippy::too_many_arguments)] // Shared grid layout helper for custom feed/speed overrides
fn custom_rows(ui: &mut Ui, id: impl std::hash::Hash, cf: &mut putiacnc_core::model::CustomFeeds, t0: &putiacnc_core::model::Tool, l1: f32, sp: f32, accent: Color32, spd: (&str, f64), so_row: bool) -> bool {
    let mut changed = false;
    let (sname, fk) = (spd.0, spd.1.max(1e-9));
    let shown = |v: f64| { let t = format!("{:.3}", v); t.trim_end_matches('0').trim_end_matches('.').to_string() };
    egui::Grid::new(id).num_columns(5).spacing([sp, 6.0]).show(ui, |ui| {
        // name, unit text, the value, the tool's value, the factor from the shown unit to the stored one
        let rows: [(&str, &str, &mut Option<f64>, f64, f64); 4] = [(tr("Spindle"), "rpm", &mut cf.rpm, t0.rpm, 1.0), (tr("Feed"), sname, &mut cf.feed, t0.feed, fk), (tr("Plunge"), sname, &mut cf.plunge, t0.plunge, fk), (tr("Stepover"), "%", &mut cf.so, t0.so, 1.0)];
        // a 3D relief has its own stepover fields, so its block stops after Plunge
        for (name, unit, own, base, k) in rows.into_iter().take(if so_row { 4 } else { 3 }) {
            rlabel(ui, l1, name);
            let ov = own.is_some();
            let mut v = own.unwrap_or(base) / k;
            ui.scope(|ui| {
                if ov { ui.visuals_mut().override_text_color = Some(accent); }
                let hi = if unit == "%" { 100.0 } else { 100000.0 / k };
                let size = [62.0, ui.spacing().interact_size.y];
                let edited = if unit=="%" {dv_w(ui,62.0,&mut v,1.0,hi,"")} else {
                    crate::widgets::num_kind(ui,size,&mut v,0.001,hi,1.0,3,"",if unit=="rpm" {crate::widgets::NumberKind::Rpm} else {crate::widgets::NumberKind::Feed(k)}).changed()
                };
                if edited { let stored = v * k; *own = if (stored - base).abs() < 1e-6 * base.abs().max(1.0) { None } else { Some(stored) }; changed = true; }
            });
            ui.weak(unit);
            let hint = tr_f("tool: {v}", &[("v", &shown(base / k))]);
            if ov { ui.label(egui::RichText::new(hint).color(accent)); } else { ui.weak(hint); }
            if ov { if reset_button(ui, tr("Use the tool's value again")) { *own = None; changed = true; } } else { ui.label(""); }
            ui.end_row();
        }
    });
    changed
}

/// The blue of a value that differs from the tool's (a lighter one in the dark theme).
fn custom_accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { let c = ui.visuals().hyperlink_color; let m = |a: u8| a + ((255 - a as u16) / 2) as u8; Color32::from_rgb(m(c.r()), m(c.g()), m(c.b())) } else { ui.visuals().hyperlink_color }
}

// The rows a card drew in this frame (tests only): `card_rows_follow_the_core_table` checks them against `tests/data/op_card_rows.json`.
#[cfg(test)]
thread_local! { pub(crate) static CARD_ROWS: std::cell::RefCell<(Vec<Setting>, Vec<Setting>, usize)> = Default::default(); }
/// Notes that the card drew the row (tests only).
fn rec(s: Setting) { #[cfg(test)] CARD_ROWS.with(|r| r.borrow_mut().0.push(s)); let _ = s; }
/// Notes that the card drew the row, greyed out unless `on` (tests only).
fn rec_off(s: Setting, on: bool) { rec(s); #[cfg(test)] if !on { CARD_ROWS.with(|r| r.borrow_mut().1.push(s)); } let _ = on; }
/// Whether the row is on the card: the core's table says so, and an advanced row only with *Advanced options* open or its option on.
fn row_on(p: &OpParams, s: Setting, tools: &[putiacnc_core::model::Tool], adv: bool) -> bool {
    opkind::visible(p.kind, s, p, tools) && (adv || opkind::folded(p.kind, s, p))
}
/// The row's tip for this kind, translated ("" when it has none).
fn tip_of(k: OpKind, s: Setting) -> &'static str { opkind::tip(k, s).map(tr).unwrap_or_default() }
/// The row's label for this kind, translated, else `fallback`.
fn label_for(k: OpKind, s: Setting, fallback: &'static str) -> &'static str { tr(opkind::label(k, s).unwrap_or(fallback)) }
/// The row's default value (0 when it has none, which the table never asks for).
fn dflt(k: OpKind, s: Setting) -> f64 { opkind::default(k, s).unwrap_or_default() }

/// "Custom feeds and speeds" for one step of a 3D relief (roughing or finishing): the checkbox and, when on, the indented block with
/// Spindle, Feed and Plunge (the stepover has its own field in the step). Returns true when something changed.
fn relief_custom(ui: &mut Ui, id: impl std::hash::Hash + Copy, cf: &mut Option<putiacnc_core::model::CustomFeeds>, t0: Option<&putiacnc_core::model::Tool>, l1: f32, sp: f32, spd: (&str, f64)) -> bool {
    let mut changed = false;
    let mut on = cf.is_some();
    if crate::widgets::check(ui, &mut on, tr("Custom feeds and speeds")).tip(tr("Use other spindle speed and feeds than the tool's for this step only. Values you leave alone keep following the tool.")).changed() {
        *cf = if on { Some(putiacnc_core::model::CustomFeeds::default()) } else { None };
        changed = true;
    }
    if let (Some(c), Some(t0)) = (cf.as_mut(), t0) {
        let accent = custom_accent(ui);
        ui.indent((id, "cfs_opts"), |ui| { changed |= custom_rows(ui, (id, "cfs"), c, t0, l1, sp, accent, spd, false); });
    }
    changed
}

/// The small round-arrow button that puts a field back to its default: a real button with the usual padding.
pub(crate) fn reset_button(ui: &mut Ui, tip: &str) -> bool {
    ui.add_sized([26.0, ui.spacing().interact_size.y], egui::Button::new("↺")).tip(tip).clicked()
}

/// The imported files (drawings and the 3D model) with their position and size, and what can be done with them.
pub(super) fn imports_section(ui: &mut Ui, d: &mut putiacnc_core::model::ProjectData, _sel: &std::collections::BTreeSet<u64>, act: &mut Option<(Option<i64>, GroupAct)>, changed: &mut bool) {
    // forget drawings whose shapes are all gone
    let alive: Vec<i64> = d.groups.iter().filter(|g| d.loops.iter().any(|l| l.grp == Some(g.id))).map(|g| g.id).collect();
    if alive.len() != d.groups.len() { d.groups.retain(|g| alive.contains(&g.id)); }
    if d.groups.is_empty() && d.relief.is_none() && d.backdrop.is_none() { return; }
    ui.separator();
    // a 3D model counts as imported (with only a model and no drawings, "all groups are text" would be true of nothing and say Text)
    let has_text = d.groups.iter().any(|g| g.text.is_some());
    let has_import = d.relief.is_some() || d.backdrop.is_some() || d.groups.iter().any(|g| g.text.is_none());
    if !crate::widgets::sidebar_header(ui, "imports", match (has_text, has_import) { (true, false) => tr("Text"), (true, true) => tr("Imported and text"), _ => tr("Imported") }) { return; }
    let (sw, sh) = (d.stock.w, d.stock.h);
    let zero = (match d.stock.zr.as_str() { "lr" | "ur" => sw, "c" => sw / 2.0, _ => 0.0 }, match d.stock.zr.as_str() { "ul" | "ur" => sh, "c" => sh / 2.0, _ => 0.0 });
    let groups = d.groups.clone();
    for g in groups {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width() - 4.0);
            let mut lock_now = g.locked;
            let mut fit = false;
            ui.horizontal(|ui| {
                long_name_r(ui, &g.name, if g.text.is_some() { 64.0 } else { 94.0 });
                // from the right: delete, lock, then fit to stock (not for a text, whose size is in the selection bar)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, Icon::Trash, true, if g.text.is_some() { tr("Delete this text") } else { tr("Delete this drawing (all its shapes)") }).clicked() { *act = Some((Some(g.id), GroupAct::Delete)); }
                    if small_toggle_button(ui, Icon::Lock, g.locked, if g.locked { tr("Unlock this drawing") } else { tr("Lock this drawing: it cannot be moved, resized, rotated or flipped by accident") }).clicked() { lock_now = !g.locked; }
                    if g.text.is_none() && crate::icons::small_icon_button_why(ui, Icon::Fit, g.locked.then(|| tr("The drawing is locked: unlock it first")), tr("Fit to stock: scale it down to the stock if it is bigger, and centre it")).clicked() { fit = true; }
                });
            });
            if lock_now != g.locked {
                if let Some(x) = d.groups.iter_mut().find(|x| x.id == g.id) { x.locked = lock_now; *changed = true; }
            }
            if g.text.is_some() {
                // a placed text: its place and size are in the selection bar, turning is the rotate handles; only what is not
                // available elsewhere is here
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
                    if ui.add_enabled(!lock_now, egui::Button::new(tr("Edit text"))).on_disabled_hover_text(tr("The text is locked: unlock it first")).tip(tr("Change the words, font, size or place (double-click the text does the same)")).clicked() { *act = Some((Some(g.id), GroupAct::EditText)); }
                    if ui.add_enabled(!lock_now, egui::Button::new(tr("To outlines"))).on_disabled_hover_text(tr("The text is locked: unlock it first")).tip(tr("The letters become ordinary shapes you can edit point by point")).clicked() { *act = Some((Some(g.id), GroupAct::ToOutlines)); }
                });
                return;
            }
            let Some(b) = shapes::bbox_many(d.loops.iter().filter(|l| l.grp == Some(g.id))) else { return };
            // Convert to Part: the drawing becomes a Part named after its file, with one instance where it is
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
                if ui.add_enabled(!lock_now, egui::Button::new(tr("Convert to Part"))).on_disabled_hover_text(tr("The drawing is locked: unlock it first"))
                    .tip(tr("The drawing becomes a part: duplicate or mirror it, and every copy changes when the part is edited")).clicked() {
                    let sel: std::collections::BTreeSet<u64> = d.loops.iter().filter(|l| l.grp == Some(g.id)).map(|l| l.id).collect();
                    let name = std::path::Path::new(&g.name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| g.name.clone());
                    if putiacnc_core::parts::make_part(d, &sel, &name).is_some() { *changed = true; }
                }
            });
            if let Some(nb) = placement_fields(ui, egui::Id::new(("grp", g.id)), b, zero, false, lock_now) {
                let new = [nb[0], nb[1], nb[0] + nb[2], nb[1] + nb[3]];
                let mut refs: Vec<&mut putiacnc_core::model::LoopData> = d.loops.iter_mut().filter(|l| l.grp == Some(g.id)).collect();
                shapes::fit_to_bbox(&mut refs, b, new);
                *changed = true;
            }
            if fit && !lock_now {
                let (w, h) = (b[2] - b[0], b[3] - b[1]);
                let k = (sw / w).min(sh / h).min(1.0);
                let (nw, nh) = (w * k, h * k);
                let new = [(sw - nw) / 2.0, (sh - nh) / 2.0, (sw + nw) / 2.0, (sh + nh) / 2.0];
                let mut refs: Vec<&mut putiacnc_core::model::LoopData> = d.loops.iter_mut().filter(|l| l.grp == Some(g.id)).collect();
                shapes::fit_to_bbox(&mut refs, b, new);
                *changed = true;
            }
        });
    }
    if let Some(bd) = d.backdrop.as_mut() {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width() - 4.0);
            let mut fit = false;
            ui.horizontal(|ui| {
                long_name_r(ui, &tr_f("Backdrop: {name}", &[("name", &bd.name)]), 164.0);
                // from the right: remove, lock, show, set the scale, fit to stock
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, Icon::Trash, true, tr("Remove the backdrop")).clicked() { *act = Some((Some(-1), GroupAct::Delete)); }
                    if small_toggle_button(ui, Icon::Lock, bd.locked, if bd.locked { tr("Unlock the picture: then you can drag it to move it and its corners to resize it") } else { tr("Lock the picture so a drag does not move it") }).clicked() { bd.locked = !bd.locked; *changed = true; }
                    if small_toggle_button(ui, if bd.visible { Icon::Eye } else { Icon::EyeOff }, !bd.visible, if bd.visible { tr("Hide the picture without removing it") } else { tr("Show the picture") }).clicked() { bd.visible = !bd.visible; *changed = true; }
                    if small_icon_button(ui, Icon::Measure, true, tr("Set the scale: click two points on the picture whose real distance you know, then type that distance")).clicked() { *act = Some((Some(-1), GroupAct::SetScale)); }
                    if small_icon_button(ui, Icon::Fit, true, tr("Fit to stock: as large as fits, centred")).clicked() { fit = true; }
                });
            });
            let b = [bd.x, bd.y, bd.x + bd.w, bd.y + bd.h()];
            if let Some(nb) = placement_fields(ui, egui::Id::new("backdrop_box"), b, zero, true, false) {
                bd.x = nb[0]; bd.y = nb[1]; bd.w = nb[2].max(0.1);
                *changed = true;
            }
            if fit {
                bd.w = sw.min(sh / bd.aspect);
                bd.x = (sw - bd.w) / 2.0; bd.y = (sh - bd.h()) / 2.0;
                *changed = true;
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(tr("Opacity"));
                let mut pct = (bd.opacity * 100.0).round();
                // the rail takes what the label and a value box of fixed width leave (the slider's own value box has no fixed width)
                let vw = 70.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x - vw - 6.0).max(60.0);
                let moved = ui.add(egui::Slider::new(&mut pct, 5.0..=100.0).show_value(false)).tip(tr("How strongly the picture shows")).changed();
                let typed = dv_w(ui, vw - 18.0, &mut pct, 5.0, 100.0, ""); ui.weak("%");
                if moved || typed { bd.opacity = (pct / 100.0).clamp(0.05, 1.0); *changed = true; }
            });
        });
    }
    // a picture (for a Photo V-carve) and a 3D model share the relief data; it is a picture when only photo operations use it
    let is_picture = d.ops.iter().any(|o| o.p.kind.is_photo()) && !d.ops.iter().any(|o| o.p.kind.is_relief());
    if let Some(rel) = d.relief.as_mut() {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_width(ui.available_width() - 4.0);
            let mut fit = false;
            ui.horizontal(|ui| {
                long_name_r(ui, &if is_picture { tr_f("Picture: {name}", &[("name", &rel.name)]) } else { tr_f("3D model: {name}", &[("name", &rel.name)]) }, 64.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if small_icon_button(ui, Icon::Trash, true, if is_picture { tr("Remove the picture (its Photo V-carve operations stop working)") } else { tr("Remove the 3D model (its relief operations stop working)") }).clicked() { *act = Some((None, GroupAct::Delete)); }
                    if small_icon_button(ui, Icon::Fit, true, tr("Fit to stock: as large as fits, centred")).clicked() { fit = true; }
                });
            });
            let (w, h) = rel.size();
            let b = [rel.x, rel.y, rel.x + w, rel.y + h];
            if let Some(nb) = placement_fields(ui, egui::Id::new("relief_box"), b, zero, true, false) {
                rel.x = nb[0]; rel.y = nb[1];
                rel.scale = (nb[2] / (rel.nx as f64 * rel.res)).max(0.001);
                *changed = true;
            }
            if !is_picture && crate::widgets::card_notes(ui) { ui.weak(crate::widgets::localize(ui, &tr_f("The model is {h} mm tall at this size; the 3D relief operation cuts that deep unless you set another depth.", &[("h", &format!("{:.1}", rel.zmax * rel.scale))]))); }
            if fit {
                let k = (sw / (rel.nx as f64 * rel.res)).min(sh / (rel.ny as f64 * rel.res));
                if rel.scale > k { rel.scale = k; }
                let (w, h) = rel.size();
                rel.x = (sw - w) / 2.0; rel.y = (sh - h) / 2.0;
                *changed = true;
            }
        });
    }
}

pub fn left_panel(ui: &mut Ui, app: &mut App) { project_panel(ui, app, false); }

/// Design's drawing warnings (`checks::drawing`), at the top of the left panel: what is wrong with the drawing, known without a
/// toolpath.
fn drawing_warnings_card(ui: &mut Ui, found: &[putiacnc_core::checks::Finding]) {
    use putiacnc_core::checks::Kind;
    for f in found {
        let level = if matches!(f.kind, Kind::NoOperation | Kind::EmptyOperation) { crate::app::Level::Info } else { crate::app::Level::Warning };
        crate::msg::line(ui, level, &f.msg).on_hover_text(tr(f.kind.title()));
    }
    ui.add_space(4.0);
}

/// Operations' Machine & Stock chip: which machine and stock are on, in two lines, and *Edit in Design*. True when that is clicked.
fn machine_stock_chip(ui: &mut Ui, d: &putiacnc_core::model::ProjectData, machine: &str) -> bool {
    let st = &d.stock;
    let size = format!("{} × {} × {}", crate::widgets::fmt_len(ui, st.w), crate::widgets::fmt_len(ui, st.h), crate::widgets::fmt_len(ui, st.t));
    let material = putiacnc_core::feeds::material(&st.cut).map(|m| tr(m.label));
    let z = super::ZMODES.iter().find(|(k, _)| *k == st.zm).map(|(_, l)| tr(l)).unwrap_or_default();
    let mut edit = false;
    egui::Frame::group(ui.style()).rounding(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.strong(if machine.is_empty() { tr("No machine") } else { machine });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                edit = ui.link(tr("Edit in Design")).on_hover_text(tr("Machine and stock are set in Design")).clicked();
            });
        });
        let mut line = size;
        if let Some(m) = material { line = format!("{line} · {m}"); }
        if !z.is_empty() { line = format!("{line} · Z0 {z}"); }
        ui.weak(line);
    });
    ui.add_space(4.0);
    edit
}
/// The Operations tab of the right panel.
pub fn ops_panel(ui: &mut Ui, app: &mut App) { project_panel(ui, app, true); }

/// One body for both panels: `ops` picks the Operations section (right panel) or the
/// Name / Stock / Selection / Tools sections (left panel), so editing and undo logic is shared.
pub(super) fn project_panel(ui: &mut Ui, app: &mut App, ops: bool) {
    if ops {crate::hoverlink::operation(ui.ctx(),None);}
    if ops && app.canvas.solo_op.is_some() && ui.button(tr("Exit Solo")).clicked() { app.canvas.solo_op=None; }
    let op_times: Vec<f64> = if ops {
        let n = app.doc.data().ops.len();
        crate::timeui::total_timing(&mut app.tp, &app.doc).map_or_else(|| vec![0.0; n], |t| t.ops.iter().map(|o| o.total()).collect())
    } else {
        Vec::new()
    };
    let timings_ready=app.tp.state.output.is_some() && !app.gen_stale();
    // each card shows its operation's notes (its warnings are in the warnings list; an empty operation says so itself)
    let op_notes: Vec<(usize, String)> = app.tp.state.output.as_ref().filter(|_| ops && timings_ready)
        .into_iter().flat_map(|out| &out.notes)
        .filter(|note| note.level == putiacnc_core::toolpath::NoteLevel::Info && note.code != putiacnc_core::toolpath::NoteCode::NoShapes)
        .filter_map(|note| Some((note.op?, note.plain().to_owned()))).collect();
    let dark = app.ui.theme.dark;
    if ops {crate::presetui::panel(ui,app);}
    let mut saved_preset=None;
    // the operation whose preset is to take its settings ("Update preset"), done once the panel lets go of the project
    let mut preset_update: Option<putiacnc_core::model::Operation> = None;
    let edit_ver = app.doc.edit_ver();
    let mut changed = false;
    let mut open_tools = false;
    // the speed unit the tool library window shows (feeds in the custom feeds block follow it)
    let spd = app.tool_speed();
    // machine picker data (read before the panel borrows the project)
    let mach_names: Vec<(String, String)> = app.libs.machines.list.iter().map(|m| (m.id.clone(), m.name.clone())).collect();
    let (mach_cur, mach_name, mach_area) = match &app.doc.data().machine {
        // a project of a version before 0.8.0: no machine is "current" until one is chosen, so any pick in the list applies
        Some(_) if putiacnc_core::machines::old_machine_note(app.doc.data()).is_some() => (String::new(), tr("Choose a machine").to_string(), String::new()),
        Some(m) => (m.id.clone(), m.name.clone(), tr_f("Work area {x} × {y} × {z}", &[("x", &crate::widgets::fmt_len(ui, m.x)), ("y", &crate::widgets::fmt_len(ui, m.y)), ("z", &crate::widgets::fmt_len(ui, m.z))])),
        None => (String::new(), String::new(), String::new()),
    };
    let mut mach_pick: Option<String> = None;
    let mut open_machines = false;
    // the left panel of Operations: a Machine & Stock chip instead of the forms, and the Clamps; Design shows the drawing warnings
    let in_ops = !ops && app.ui.step == crate::app::Step::Operations;
    let drawing_warnings = (!ops && app.ui.step == crate::app::Step::Design).then(|| app.drawing_findings());
    let mut edit_in_design = false;
    let mut group_act: Option<(Option<i64>, GroupAct)> = None;
    let mut obj_action: Option<crate::objlist::PanelAction> = None;
    // plug moved onto or off a separate piece: (pocket id, plug id, the piece)
    let mut piece_act: Option<(i64, i64, Option<putiacnc_core::model::PlugPiece>)> = None;
    // the buttons that add operations stay put above the list; only the list scrolls
    let mut add_kind: Option<OpKind> = None;
    // the eye only changes the 3D preview, so it is only there while that tab is open
    let in3d = app.ui.shows_3d();
    if ops {
        let d = app.doc.data();
        let sel = app.doc.selection();
        let collapsed = &mut app.ui.collapsed;
        // two rows: the plain operations with the collapse button at the right edge, then Inlay (it adds two operations)
        // an operation is made for the shapes that are selected, so the buttons wait for a selection
        let has_sel = d.loops.iter().any(|l| sel.contains(&l.id));
        let all_folded = d.ops.iter().all(|o| collapsed.contains(&o.id));
        let has_model = d.relief.is_some();
        // the eight buttons: Profile, Pocket, V-carve, Drill, then Inlay, Draw, 3D relief, Photo
        let labels = [tr("Profile"), tr("Pocket"), tr("V-carve"), tr("Drill"), tr("Inlay"), tr("Draw"), tr("3D relief"), tr("Photo"), tr("Flute")];
        let mut button = |ui: &mut Ui, i: usize| {
            let (icon, kind, _) = [(Icon::Profile, OpKind::Outside, has_sel), (Icon::Pocket, OpKind::Pocket, has_sel), (Icon::VCarve, OpKind::VCarve, has_sel), (Icon::Drill, OpKind::Drill, has_sel), (Icon::Inlay, OpKind::Inlay, has_sel), (Icon::Pen, OpKind::Draw, has_sel), (Icon::Relief, OpKind::Relief, has_model), (Icon::VCarve, OpKind::Photo, has_model), (Icon::Flute, OpKind::Flute, has_sel)][i];
            let tip = match i {
                4 => tr("Add an inlay: a pocket operation and a matching plug operation (a mirrored copy of the selection beside it)").to_string(),
                5 => tr("Add a Draw operation: a pen follows the outlines of the selected shapes (for a plotter: choose a pen tool)").to_string(),
                6 => tr("Carve the imported 3D model: roughing, then a finishing pass that follows the surface").to_string(),
                7 => tr("Photo V-carve: etch the imported picture with a V-bit, deeper where it is darker").to_string(),
                8 => tr("Add a Flute operation: the tool follows the selected paths with a depth that changes along them (tapered flutes, ramps), optionally weaving a pattern").to_string(),
                _ => tr_f("Add a {label} operation for the selected shapes", &[("label", &labels[i])]),
            };
            // greyed out with the reason: nothing selected, no model or picture, or no cutter that can do it
            let why = putiacnc_core::why::add_operation(d, sel, kind).map(tr);
            let r = crate::widgets::why_ui(ui.add_enabled_ui(why.is_none(), |ui| icon_text_button(ui, icon, labels[i], &tip, None)), why).inner;
            if r.clicked() { add_kind = Some(kind); }
        };
        let mut fold = |ui: &mut Ui| {
            let (icon, tip) = if all_folded { (Icon::Unfold, tr("Expand all operations")) } else { (Icon::Fold, tr("Collapse all operations")) };
            if small_icon_button(ui, icon, true, tip).clicked() {
                if all_folded { collapsed.clear(); } else { *collapsed = d.ops.iter().map(|o| o.id).collect(); }
            }
        };
        // two groups, each on its own line (the plain operations with the collapse button at the right edge; then Inlay, Draw, 3D relief, Photo), but a group
        // whose buttons are wider than the panel (a language with longer words) is split over as many lines as it needs: a button that does not fit
        // would push the whole panel wider
        let (pad, sp) = (ui.spacing().button_padding.x, ui.spacing().item_spacing.x);
        let widths: Vec<f32> = labels.iter().map(|l| 2.0 * pad + 26.0 + super::tw(ui, l)).collect();
        let avail = ui.available_width();
        let fold_w = if d.ops.is_empty() { 0.0 } else { 22.0 };
        let group_fits = |r: std::ops::Range<usize>, reserve: f32| widths[r].iter().map(|w| w + sp).sum::<f32>() + reserve <= avail + 6.0;
        // the usual two lines; when either does not fit, all eight buttons are packed line by line instead (full lines first, the last one partly filled)
        let groups: Vec<(std::ops::Range<usize>, bool)> = if group_fits(0..4, fold_w) && group_fits(4..9, 0.0) { vec![(0..4, true), (4..9, false)] } else { vec![(0..9, true)] };
        for (group, with_fold) in groups {
            let reserve = if with_fold { fold_w } else { 0.0 };
            let mut lines: Vec<Vec<usize>> = vec![vec![]];
            let mut used = reserve;
            for i in group {
                let w = widths[i] + sp;
                let last = lines.len() - 1;
                if used + w > avail + 6.0 && !lines[last].is_empty() { lines.push(vec![]); used = 0.0; }
                used += w;
                let last = lines.len() - 1;
                lines[last].push(i);
            }
            for (n, line) in lines.iter().enumerate() {
                ui.horizontal(|ui| {
                    for &i in line { button(ui, i); }
                    if n == 0 && with_fold && !d.ops.is_empty() { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| fold(ui)); }
                });
            }
        }
        ui.separator();
    }
    // the widgets edit the project through one continuous edit per frame (it opens an undo step only when they change something);
    // the selection they may set is a copy, put back afterwards
    let mut sel_copy = app.doc.selection().clone();
    let mut panel_changed = crate::app::Changed::default();
    let mut eye_out: Option<(i64, bool)> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show_following(ui, |ui| {
        let sel = &mut sel_copy;
        let App { doc, canvas: crate::app::CanvasState { tab_edit, overlays: crate::app::Overlays { clamps: show_clamps, .. }, solo_op, .. }, ui: crate::app::Chrome { collapsed, op_sel, prefs, .. }, .. } = app;
        let presets = prefs.operation_presets.clone();
        if let Some(found) = drawing_warnings.as_deref().filter(|f| !f.is_empty()) { drawing_warnings_card(ui, found); }
        if in_ops { edit_in_design = machine_stock_chip(ui, doc.data(), &mach_name); }
        if !ops && !in_ops {
        // ---- machine -----------------------------------------------------------------
        if crate::widgets::sidebar_header(ui, "machine", tr("Machine")) {
        ui.horizontal(|ui| {
            let mw = (ui.available_width() - 10.0).max(80.0);
            egui::ComboBox::from_id_source("project_machine").width(mw).selected_text(elide(ui, &mach_name, mw - 30.0)).show_ui(ui, |ui| {
                for (id, name) in &mach_names {
                    if ui.selectable_label(*id == mach_cur, name).clicked() && *id != mach_cur { mach_pick = Some(id.clone()); }
                }
                ui.separator();
                if ui.selectable_label(false, tr("Manage machines…")).tip(tr("Create and edit machines")).clicked() { open_machines = true; ui.close_menu(); }
            });
        });
        ui.weak(&mach_area);
        }
        }
        let (_, c) = doc.edit_continuous(None, |d| {

        if !ops && !in_ops { let _ = stock_card(ui, d, &mut changed); }
        // clamps hold the work down and change the toolpath's clearance: they sit beside the operations
        if in_ops { let aw = ui.available_width(); clamps_card(ui, d, show_clamps, aw - 12.0, aw, &mut changed); }
        if ops {
        // ---- operations --------------------------------------------------------------
        // the operation list, its buttons row and the editor frame all share this width
        let lw = ui.available_width();
        if let Some(why) = add_kind.and_then(|k| shapes::tool_missing(d, k)) {
            // nothing to make the operation with: say so, rather than make one that cannot work
            let now = ui.input(|i| i.time);
            ui.ctx().data_mut(|x| x.insert_temp(egui::Id::new("status_note"), (why.to_string(), now)));
            add_kind = None;
        }
        if let Some(kind) = add_kind {
            let moved = shapes::add_operation(d, sel, kind);
            changed = true;
            // Existing references survive: this operation reuses the selected geometry.
            if moved.is_some_and(|from|!from.is_empty()) {
                let now=ui.input(|i|i.time);
                ui.ctx().data_mut(|x|x.insert_temp(egui::Id::new("status_note"),(tr("Geometry reused: existing operations keep their links").to_string(),now)));
            }
        }
        let tools = d.tools.clone();
        // the tools the operations use, in order of first use: the tool pickers offer them first
        let mut job_tools: Vec<String> = Vec::new();
        for o in &d.ops { for t in std::iter::once(&o.p.tool).chain(o.p.tool2.iter()).chain(o.p.rest.iter()) { if !t.is_empty() && !job_tools.contains(t) { job_tools.push(t.clone()); } } }
        // the tools in the machine's tool rack (with their slot): the tool pickers offer them first, they are loaded already
        let rack_tools: Vec<(String, u16)> = d.machine.as_ref().map(|m| m.tool_table.iter().map(|s| (s.tool_id.clone(), s.number)).collect()).unwrap_or_default();
        let machine_now = d.machine.clone();
        let cut_mat = d.stock.cut.clone();
        let mut act_remove: Option<usize> = None;
        let mut act_move: Option<(usize, i32)> = None;
        let mut act_use: Option<(i64, shapes::Membership)> = None;
        // the manual tabs the Parts hold for an operation: cleared (None) or seeded with n evenly spaced tabs per shape
        let mut part_tabs_act: Option<(i64, Option<usize>)> = None;
        // the eye: Some((id, only)) toggles that operation in the 3D preview; with Alt it is shown alone
        let mut act_eye: Option<(i64, bool)> = None;
        let hidden_now = d.hidden_ops.clone();
        // operations that own a selected shape get an outline; the list scrolls to the first one when the selection changes
        let sel_ops: std::collections::HashSet<i64> = if sel.is_empty() {
            std::collections::HashSet::new()
        } else {
            d.loops.iter().chain(d.parts.iter().flat_map(|p| p.loops.iter())).filter(|l| sel.contains(&l.id)).flat_map(|l| l.ops.iter().copied()).collect()
        };
        let hi_ids: Vec<i64> = d.ops.iter().filter(|o| sel_ops.contains(&o.id)).map(|o| o.id).collect();
        let hi_key = egui::Id::new("op_highlight_prev");
        let hi_prev: Vec<i64> = ui.data(|x| x.get_temp(hi_key)).unwrap_or_default();
        let scroll_key = egui::Id::new("op_scroll_target");
        let scroll_target: Option<i64> = ui.data_mut(|x| x.remove_temp(scroll_key));
        let mut hi_scroll = scroll_target.is_none() && hi_ids != hi_prev && !hi_ids.is_empty();
        ui.data_mut(|x| x.insert_temp(hi_key, hi_ids.clone()));
        let mut drag_rows=Vec::new();
        let mut preset_act: Option<(i64, crate::presetui::Act)> = None;
        // several operations selected: their shared settings, edited together
        crate::multiopui::card(ui, d, op_sel, &mut changed);
        let multi = op_sel.len() >= 2;
        let op_counts: std::sync::Arc<Vec<(usize, usize)>> = {
            let cid = egui::Id::new("op_shape_counts_memo");
            match ui.data(|x| x.get_temp::<(u64, std::sync::Arc<Vec<(usize, usize)>>)>(cid)) {
                Some((v, c)) if v == edit_ver && c.len() == d.ops.len() => c,
                _ => {
                    // the shapes as they are cut: live-array copies and every placement of a Part count
                    let cut = putiacnc_core::expand::cutting(d);
                    let counts: Vec<(usize, usize)> = d.ops.iter().map(|o| {
                        let n = cut.unit_count_of(cut.loops.iter().filter(|l| l.uses_operation(o.id)));
                        let nh = cut.unit_count_of(cut.loops.iter().filter(|l| l.uses_operation(o.id) && d.shape_hidden(l)));
                        (n, nh)
                    }).collect();
                    let arc = std::sync::Arc::new(counts);
                    ui.data_mut(|x| x.insert_temp(cid, (edit_ver, std::sync::Arc::clone(&arc))));
                    arc
                }
            }
        };
        for i in 0..d.ops.len() {
            let o = &d.ops[i];
            let (n, nh) = op_counts[i];
            let tool = d.tools.iter().find(|t| t.id == o.p.tool).map(|t| clean(&t.name)).unwrap_or_else(|| tr("no tool").into());
            let text = format!("{}. {}", i + 1, operation_name(o));
            // shapes on a hidden layer are still cut: the subtitle says how many of them are hidden
            let hid = if nh == 0 { String::new() } else if nh == n { tr(", hidden").to_string() } else { tr_f(", {n} hidden", &[("n", &nh)]) };
            let sub = if !opkind::shows(o.p.kind, Setting::Shapes, &o.p) { tool.clone() } else { tr_f("{tool} · {shapes}{hidden}", &[("tool", &tool), ("shapes", &tr_n(n as u64, "{n} shape", "{n} shapes")), ("hidden", &hid)]) };
            let timing=if timings_ready {op_times.get(i).copied().map(crate::app::fmt_time)} else {None}.unwrap_or_else(||"…".into());
            let details=format!("{text}\n{sub} · {} · {timing}",crate::widgets::fmt_len(ui,o.p.depth));
            let diameter=d.tools.iter().find(|t|t.id==o.p.tool).map(|t|format!("Ø{}",putiacnc_core::toollib::fmt_dia(t.dia,&t.sys,true))).unwrap_or_else(||tr("no tool").into());
            let sub=format!("{diameter} · {} · {timing}",crate::widgets::fmt_len(ui,o.p.depth));
            let id = o.id;
            let o_kind = o.p.kind;
            let n_ops = d.ops.len();
            let sy = ui.spacing().item_spacing.y;
            // Tab goes round inside the card it is in (a folded card has little to visit, so it takes no part)
            let trap = (!collapsed.contains(&id)).then(|| crate::csd::card_begin(ui, id));
            let card_hdr: (egui::Rect, bool, Color32);
            {
                let kind_icon = crate::icons::kind_icon(o_kind);
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(lw, 40.0), egui::Sense::click());
                let selected = hi_ids.contains(&id) || crate::hoverlink::active(ui.ctx(),id);
                if resp.hovered(){crate::hoverlink::operation(ui.ctx(),Some(id));}
                let resp = resp.on_hover_text(format!("{}\n{details}",tr("Click to open or close this operation and select its shapes in the drawing. Ctrl+click or Shift+click more operations to edit their shared settings together.")));
                resp.context_menu(|ui|{if let Some(p)=crate::presetui::save_menu(ui,o,d){saved_preset=Some((id,p));}});
                let folded = collapsed.contains(&id);
                let base = crate::theme::op_color(i, dark);
                let fill = if selected { base } else if resp.hovered() { base.gamma_multiply(0.82) } else { base.gamma_multiply(0.66) };
                let fill = if in3d && hidden_now.contains(&id) { fill.gamma_multiply(0.55) } else { fill };
                let rnd = if folded { egui::Rounding::same(6.0) } else { egui::Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 } };
                ui.painter().rect_filled(rect, rnd, fill);
                card_hdr = (rect, selected, base);
                if scroll_target == Some(id) { ui.scroll_to_rect(rect.expand(4.0), Some(egui::Align::Min)); }
                // the operations that own the shapes selected in the drawing are brighter and outlined
                if selected {
                    if folded { ui.painter().rect_stroke(rect.expand(1.5), 7.0, egui::Stroke::new(2.5_f32, ui.visuals().text_color())); }
                    if hi_scroll { ui.scroll_to_rect(rect.expand(8.0), Some(egui::Align::Center)); hi_scroll = false; }
                }
                // white text on dark colours, near-black on light ones
                let lum = 0.299 * base.r() as f32 + 0.587 * base.g() as f32 + 0.114 * base.b() as f32;
                let ink = if lum > 150.0 { Color32::from_rgb(0x1e, 0x1e, 0x1e) } else { Color32::WHITE };
                let col = ink;
                let sub_col = ink.gamma_multiply(0.8);
                let body = egui::TextStyle::Body.resolve(ui.style());
                let small = egui::TextStyle::Small.resolve(ui.style());
                let chev_rect = egui::Rect::from_min_size(rect.min, egui::vec2(30.0, rect.height()));
                let chev = ui.interact(chev_rect, ui.id().with(("op_fold", id)), egui::Sense::click()).tip(if folded { tr("Show the settings") } else { tr("Hide the settings") });
                if chev.hovered() { ui.painter().rect_filled(chev_rect.shrink2(egui::vec2(3.0, 8.0)), 5.0, ink.gamma_multiply(0.18)); }
                paint_icon(ui.painter(), if folded { Icon::ChevR } else { Icon::ChevD }, egui::pos2(rect.min.x + 15.0, rect.center().y), ink, 0.62);
                crate::opdrag::handle(ui,egui::Rect::from_min_size(rect.min+egui::vec2(30.0,0.0),egui::vec2(25.0,40.0)),id);
                paint_icon(ui.painter(), kind_icon, egui::pos2(rect.min.x + 42.0, rect.center().y), ink, 0.6);
                let btn_w = if in3d { 5.0 * 26.0 + 4.0 * 2.0 } else { 4.0 * 26.0 + 3.0 * 2.0 };
                // what room the two lines have between the icon and the buttons; a longer one ends in an ellipsis
                let room = (rect.width() - 60.0 - btn_w - 12.0).max(20.0);
                let fit = |s: String, font: &egui::FontId, c: Color32| {
                    let mut chars: Vec<char> = s.chars().collect();
                    let mut g = ui.painter().layout_no_wrap(s, font.clone(), c);
                    while g.size().x > room && !chars.is_empty() {
                        chars.pop();
                        let t: String = chars.iter().collect::<String>().trim_end().to_string() + "…";
                        g = ui.painter().layout_no_wrap(t, font.clone(), c);
                    }
                    g
                };
                let g1 = fit(text, &body, col);
                let g2 = fit(sub, &small, sub_col);
                let top = rect.center().y - (g1.size().y + g2.size().y) / 2.0;
                let clip = ui.painter().with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x - btn_w - 8.0, rect.max.y)));
                let h1 = g1.size().y;
                clip.galley(egui::pos2(rect.min.x + 60.0, top), g1, col);
                clip.galley(egui::pos2(rect.min.x + 60.0, top + h1), g2, sub_col);
                if chev.clicked() { if folded { collapsed.remove(&id); } else { collapsed.insert(id); } }
                else if resp.clicked() {
                    // Ctrl or Shift: this operation joins (or leaves) the ones edited together, and its shapes join the selection
                    let adds = |m: &egui::Modifiers| m.ctrl || m.command || m.shift;
                    let add = ui.input(|x| adds(&x.modifiers) || x.events.iter().any(|e| matches!(e, egui::Event::PointerButton { modifiers, .. } if adds(modifiers))));
                    // a plain click also opens or closes the card (Ctrl/Shift only picks it for editing together)
                    if !add { if folded { collapsed.remove(&id); } else { collapsed.insert(id); } }
                    *op_sel = crate::multiopui::click(op_sel, id, add);
                    let mine = d.loops.iter().filter(|l| l.uses_operation(id)).map(|l| l.id);
                    if add { *sel = d.loops.iter().filter(|l| op_sel.iter().any(|o| l.uses_operation(*o))).map(|l| l.id).collect(); } else { *sel = mine.collect(); }
                }
                // one of the operations edited together: a check mark at the left of its title
                if multi && op_sel.contains(&id) {
                    ui.painter().rect_stroke(rect.shrink(1.0), 6.0, egui::Stroke::new(2.0_f32, ui.visuals().selection.stroke.color));
                    ui.painter().text(egui::pos2(rect.max.x - btn_w - 14.0, rect.min.y + 9.0), egui::Align2::CENTER_CENTER, "✔", egui::FontId::proportional(12.0), ink);
                }
                // up / down / delete sit inside the row, on its right
                let brect = egui::Rect::from_min_size(egui::pos2(rect.max.x - btn_w - 6.0, rect.center().y - 13.0), egui::vec2(btn_w, 26.0));
                ui.allocate_ui_at_rect(brect, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.horizontal(|ui| {
                        let off = hidden_now.contains(&id);
                        if small_toggle_button(ui,Icon::Solo,*solo_op==Some(id),tr("Solo this operation in 2D and 3D; click again to show all")).clicked() { *solo_op=if *solo_op==Some(id) {None} else {Some(id)}; }
                        if in3d {
                        let tip = if off { tr("Hidden in the 3D preview. Click to show it (Alt-click: show only this one)") } else { tr("Shown in the 3D preview. Click to hide it (Alt-click: show only this one)") };
                        if small_icon_button(ui, if off { Icon::EyeOff } else { Icon::Eye }, true, tip).clicked() { act_eye = Some((id, ui.input(|x| x.modifiers.alt))); }
                        }
                        if crate::icons::small_icon_button_why(ui, Icon::Up, putiacnc_core::why::move_op(i, n_ops, true).map(tr), tr("Move up (runs earlier)")).clicked() { act_move = Some((i, -1)); }
                        if crate::icons::small_icon_button_why(ui, Icon::Down, putiacnc_core::why::move_op(i, n_ops, false).map(tr), tr("Move down (runs later)")).clicked() { act_move = Some((i, 1)); }
                        if small_icon_button(ui, Icon::Trash, true, tr("Delete operation")).clicked() { act_remove = Some(i); }
                    });
                });
            }
            if collapsed.contains(&id) { ui.add_space(2.0); } else { ui.spacing_mut().item_spacing.y = 0.0; }
            if !collapsed.contains(&id) {
            let loops = &d.loops;
            // the shapes of Parts: features that operations attach to like shapes
            let features: Vec<&putiacnc_core::model::LoopData> = d.parts.iter().flat_map(|p| p.loops.iter()).collect();
            let held_tabs = putiacnc_core::parts::part_tab_count(d, id);
            let stock_t = d.stock.t;
            // a relief follows the model's height until a depth is typed in
            if opkind::depth_follows_model(&d.ops[i].p) {
                let eff = putiacnc_core::toolpath::relief_depth(d, &d.ops[i].p);
                if (d.ops[i].p.depth - eff).abs() > 1e-9 { d.ops[i].p.depth = eff; changed = true; }
            }
            let model_h = d.relief.as_ref().map(|r| r.zmax * r.scale);
            let prev_id = i.checked_sub(1).map(|j| d.ops[j].id).unwrap_or(0);
            let main_stock = d.stock.clone();
            let pstatus = putiacnc_core::op_presets::status(&d.ops[i], &presets, d);
            // the length a flute's previews show: its longest path
            let flute_len = putiacnc_core::flute::longest_path(d, id);
            // the layers, for cutting a whole layer (phase 11): id and name
            let layer_names: Vec<(i64, String)> = d.all_layers().into_iter().map(|l| (l.id, l.name)).collect();
            // the top-level shapes it cuts by layer only (not linked): Select operation shapes takes them too
            let by_layer: Vec<u64> = if d.ops[i].p.layers.is_empty() { vec![] } else { d.loops.iter().filter(|l| !l.uses_operation(id) && d.op_cuts(&d.ops[i], l)).map(|l| l.id).collect() };
            let o = &mut d.ops[i];
            // one card with the header: the same colour all round, flat where the two meet
            let card_col = if card_hdr.1 { card_hdr.2 } else { card_hdr.2.gamma_multiply(0.66) };
            let body_card = egui::Frame::none().inner_margin(egui::Margin::same(7.5)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = sy;
                ui.set_width(lw - 15.0);
                ui.horizontal(|ui| {
                    ui.label(tr("Name"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut o.name).hint_text(tr("Operation name")).desired_width(ui.available_width()-4.0)).changed();
                });
                // made from a preset: whether it still matches, and the ways back
                if !matches!(pstatus, putiacnc_core::op_presets::Status::None) { rec(Setting::Preset); }
                if let Some(a) = crate::presetui::status_line(ui, &pstatus) { preset_act = Some((id, a)); }
                let p = &mut o.p;
                if opkind::shows(p.kind, Setting::Shapes, p) {
                    rec(Setting::Shapes);
                    let all = || loops.iter().chain(features.iter().copied());
                    let mine = all().filter(|l| l.uses_operation(id)).count() + by_layer.len();
                    let shared = all().filter(|l|l.uses_operation(id) && l.ops.len()>1).count();
                    let to_add = all().any(|l| sel.contains(&l.id) && !l.uses_operation(id));
                    let to_remove = all().any(|l| sel.contains(&l.id) && l.uses_operation(id));
                    if shared>0 {ui.weak(tr_n(shared as u64,"{n} shared shape: edits update every linked operation","{n} shared shapes: edits update every linked operation"));}
                    ui.push_id(("membership", id), |ui| { ui.horizontal(|ui| {
                        // as they are cut: every placement of a Part and every live-array copy counts
                        ui.weak(tr_n(op_counts[i].0 as u64, "{n} shape", "{n} shapes"));
                        ui.menu_button(tr("Edit shapes…"), |ui| {
                            ui.set_width(270.0);
                            if ui.add_enabled(mine > 0, egui::Button::new(tr("Select operation shapes"))).on_disabled_hover_text(tr("This operation has no shapes yet")).clicked() {
                                *sel = all().filter(|l| l.uses_operation(id)).map(|l| l.id).chain(by_layer.iter().copied()).collect(); ui.close_menu();
                            }
                            ui.separator();
                            for (label, enabled, action) in [
                                (tr("Add selected shapes"), to_add, shapes::Membership::Add),
                                (tr("Remove selected shapes"), to_remove, shapes::Membership::Remove),
                                (tr("Replace with selection"), !sel.is_empty(), shapes::Membership::Replace),
                            ] {
                                if ui.add_enabled(enabled, egui::Button::new(label)).on_disabled_hover_text(if matches!(action, shapes::Membership::Replace) { tr("Select shapes first") } else if matches!(action, shapes::Membership::Add) { tr("Select shapes that this operation does not cut yet") } else { tr("Select shapes that this operation cuts") }).clicked() { act_use = Some((id, action)); ui.close_menu(); }
                            }
                            ui.weak(tr("Adding shapes keeps their links to other operations. Removing or replacing affects only this operation."));
                            ui.weak(tr("Shift-click shapes in the drawing to adjust the selection."));
                            ui.separator();
                            // operations by layer: everything on a ticked layer is cut too, also what is drawn on it later
                            ui.menu_button(tr("Cut whole layers"), |ui| {
                                for (lid, name) in &layer_names {
                                    let mut on = p.layers.contains(lid);
                                    if ui.checkbox(&mut on, name.as_str()).on_hover_text(tr("Cut every shape on this layer, also the ones drawn on it later")).changed() {
                                        if on { p.layers.push(*lid); p.layers.sort_unstable(); } else { p.layers.retain(|x| x != lid); }
                                        changed = true;
                                    }
                                }
                            });
                        });
                    }); });
                }
                if opkind::shows(p.kind, Setting::Layers, p) {
                    rec(Setting::Layers);
                    ui.push_id(("by_layer", id), |ui| { ui.horizontal_wrapped(|ui| {
                        ui.weak(tr("Also cuts layers:")).on_hover_text(tr("Every shape on these layers is cut by this operation, once, whether it is linked or not"));
                        let mut gone = None;
                        for lid in p.layers.iter() {
                            let name = layer_names.iter().find(|(x, _)| x == lid).map(|(_, n)| n.clone()).unwrap_or_else(|| tr("(deleted layer)").to_string());
                            if ui.small_button(format!("{name} ×")).on_hover_text(tr("Stop cutting this layer (shapes linked by hand stay)")).clicked() { gone = Some(*lid); }
                        }
                        if let Some(g) = gone { p.layers.retain(|x| *x != g); changed = true; }
                    }); });
                }
                let sp = ui.spacing().item_spacing.x;
                let bf = egui::TextStyle::Body.resolve(ui.style());
                let tw_of = |ui: &Ui, s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_string(), bf.clone(), Color32::WHITE).size().x);
                // 2 x 2 grid: Type | Cut  /  Tool | Depth
                let l1 = tw_of(ui, tr("Type")).max(tw_of(ui, tr("Tool"))).max(tw_of(ui, tr("Depth"))).max(tw_of(ui, tr("Rough"))).max(tw_of(ui, tr("Finish"))).max(tw_of(ui, tr("Spindle"))).max(tw_of(ui, tr("Stepover"))).max(tw_of(ui, tr("Pen down"))).max(tw_of(ui, tr("Corners"))).max(if opkind::shows(p.kind, Setting::Flat, p) { tw_of(ui, tr("Flat depth")).max(tw_of(ui, tr("Clear with"))) } else { 0.0 });
                let l3 = tw_of(ui, tr("Cut")).max(tw_of(ui, tr("Pass")));
                // fixed widths: the right column never depends on the selected text, so nothing resizes
                let cw = tw_of(ui, tr("Conventional")) + 36.0;
                let lc = (ui.available_width() - l1 - l3 - cw - 3.0 * sp - 34.0).max(100.0);
                let grid_w = ui.available_width();
                egui::Grid::new(("op_grid", id)).num_columns(4).spacing([sp - 2.0, 10.0]).show(ui, |ui| {
                    rlabel(ui, l1, tr("Type"));
                    // a profile chooses its side here; every other kind shows only its own name
                    let choices: Vec<(&str, &str)> = p.kind.choices().iter().map(|k| (k.as_str(), k.type_key())).collect();
                    // when the name of the type does not fit beside the Cut box (a language with longer words), Cut goes on a line of its own
                    let type_w = tw_of(ui, &label_of(&choices, p.kind.as_str())) + 46.0;
                    let split = lc + 10.0 < type_w;
                    let kind_w = if split { type_w.min(grid_w - l1 - 24.0) } else { lc + 10.0 };
                    let mut kind_s = p.kind.as_str().to_string();
                    if combo_w(ui, kind_w, &format!("kind{id}"), &mut kind_s, &choices, "", if p.kind.is_profile() { tr("Profile: cut outside, inside or on the line") } else { tr("Operation type") }) {
                        if let Some(k) = OpKind::parse(&kind_s) { p.kind = k; }
                        changed = true;
                    }
                    if split { ui.end_row(); rlabel(ui, l1, tr("Cut")); } else { rlabel(ui, l3, tr("Cut")); }
                    let dir_off = opkind::why_off(p.kind, Setting::Dir, p);
                    rec_off(Setting::Dir, dir_off.is_none());
                    crate::widgets::why_ui(ui.add_enabled_ui(dir_off.is_none(), |ui| {
                        let (c, _) = combo_w2(ui, cw + 2.0, &format!("dir{id}"), &mut p.dir, DIRS, "", tr("Cut direction: climb or conventional"));
                        changed |= c;
                    }), dir_off.map(tr));
                    ui.end_row();
                    ui.end_row();
                });
                ui.add_space(4.0);
                // the kind as the Type box left it this frame
                let k = p.kind;
                if k.card() == Card::Picture {
                    ui.add_space(4.0);
                    // the picture is etched with a V-bit along parallel lines, deeper where it is darker
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        let tool_w = (ui.available_width() - l1 - 2.0 * sp - 8.0).max(100.0);
                        rlabel(ui, l1, tr("Tool"));
                        rec(Setting::Tool);
                        let cur = tools.iter().find(|t| t.id == p.tool).map(|t| clean(&t.name)).unwrap_or_else(|| tr("none").into());
                        let cur = elide(ui, &cur, tool_w - 30.0);
                        let (r, pk) = crate::toolpick::picker(ui, ("optool", id), tool_w, cur, Some(p.tool.as_str()), &rack_tools, &job_tools, &tools, |t| k.tool_fits(t));
                        r.tip(tr("A V-bit or an engraving bit: the narrower its angle, the finer the lines"));
                        match pk { Some(crate::toolpick::Picked::Tool(t)) => { p.tool = t; changed = true; } Some(crate::toolpick::Picked::Manage) => open_tools = true, None => {} }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        rlabel(ui, l1, tr("Depth"));
                        rec(Setting::Depth);
                        let (lo, hi) = opkind::range(k, Setting::Depth);
                        if dl_w(ui, 58.0, &mut p.depth, lo, hi, "") { changed = true; }
                        ui.weak(crate::widgets::len_unit(ui));
                        ui.weak(tr("for black"));
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        rlabel(ui, l1, tr("Spacing"));
                        rec(Setting::FinishStepover);
                        let mut v = p.f_so.unwrap_or(dflt(k, Setting::FinishStepover));
                        let (lo, hi) = opkind::range(k, Setting::FinishStepover);
                        if dv_w(ui, 48.0, &mut v, lo, hi, "") { p.f_so = Some(v); opkind::on_change(k, Setting::FinishStepover, p); changed = true; }
                        ui.weak("%");
                        ui.weak(tr("of the groove width"));
                        if p.f_so.is_some() && reset_button(ui, tr("Lines as far apart as the grooves are wide at full depth")) { p.f_so = None; changed = true; }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        rlabel(ui, l1, tr("Lines"));
                        rec(Setting::FinishLines);
                        let cur = p.f_dir.clone().unwrap_or_else(|| "x".into());
                        let name = |d: &str| match d { "y" => tr("Along Y"), "xy" => tr("Along X, then Y"), _ => tr("Along X") };
                        egui::ComboBox::from_id_source(("pdir", id)).width(150.0).selected_text(name(&cur)).show_ui(ui, |ui| {
                            for d in ["x", "y", "xy"] {
                                if ui.selectable_label(cur == d, name(d)).clicked() && cur != d { p.f_dir = if d == "x" { None } else { Some(d.into()) }; changed = true; }
                            }
                        }).response.on_hover_text(tr("The direction of the lines. Both directions (twice the time) give a denser, darker picture"));
                    });
                } else if k.card() == Card::Relief {
                    ui.add_space(4.0);
                    // total depth, shared by both steps
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        rlabel(ui, l1, tr("Depth"));
                        rec(Setting::Depth);
                        let (lo, hi) = opkind::range(k, Setting::Depth);
                        if dl_w(ui, 58.0, &mut p.depth, lo, hi, "") { opkind::on_change(k, Setting::Depth, p); changed = true; }
                        ui.weak(crate::widgets::len_unit(ui));
                        if p.d_man {
                            if reset_button(ui, tr("Follow the model's height again")) { p.d_man = false; changed = true; }
                            ui.weak(tr("typed in"));
                        } else {
                            match model_h {
                                Some(h) if h > stock_t + 1e-6 => { ui.weak(crate::widgets::localize(ui, &tr_f("model is {h} mm: capped by stock", &[("h", &format!("{:.1}", h))]))); }
                                _ => { ui.weak(tr("the model's height")); }
                            }
                        }
                    });
                    let tools_ref: &[putiacnc_core::model::Tool] = &tools;
                    // one pick list for both steps; `flat_only` limits it to flat end mills
                    let pick = |ui: &mut Ui, src: (&str, i64), w: f32, cur: &str, flat_only: bool, tip: &str| -> Option<String> {
                        let name = tools_ref.iter().find(|t| t.id == cur).map(|t| clean(&t.name)).unwrap_or_else(|| tr("none").into());
                        let name = elide(ui, &name, w - 30.0);
                        let mut got = None;
                        let mut keep = false;
                        let combo = egui::ComboBox::from_id_source(src).width(w).height(420.0).selected_text(name).show_ui(ui, |ui| {
                            for (sys, label) in [("mm", tr("Metric")), ("in", tr("Imperial"))] {
                                if !tools_ref.iter().any(|t| t.sys == sys && t.shape != "pen" && (!flat_only || t.shape == "flat")) { continue; }
                                ui.weak(label);
                                for t in tools_ref.iter().filter(|t| t.sys == sys && t.shape != "pen" && (!flat_only || t.shape == "flat")) {
                                    let dia = putiacnc_core::toollib::fmt_dia(t.dia, &t.sys, true);
                                    if ui.selectable_label(cur == t.id, format!("{}  ({})", clean(&t.name), dia)).clicked() { got = Some(t.id.clone()); }
                                }
                            }
                            if got.is_some() { ui.close_menu(); } else if crate::widgets::click_inside_popup(ui) { keep = true; } // a click on tr("Metric") / tr("Imperial") leaves it open
                        });
                        if keep { crate::widgets::reopen_combo(ui, src); }
                        combo.response.tip(tip);
                        got
                    };
                    let lw2 = tw_of(ui, tr("Stepover")).max(tw_of(ui, tr("Pass"))).max(tw_of(ui, tr("Leave"))).max(tw_of(ui, tr("Tool")));
                    let tool_w = (ui.available_width() - lw2 - sp - 28.0).max(100.0);
                    // ---- roughing
                    ui.add_space(4.0);
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut on = !p.r_off;
                        rec(Setting::Rough);
                        if crate::widgets::check(ui, &mut on, egui::RichText::new(tr("Roughing")).strong()).tip(tr("Removes the bulk with a flat end mill, leaving a little for the finishing step")).changed() { p.r_off = !on; changed = true; }
                        if opkind::shows(k, Setting::Tool2, p) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Tool"));
                                rec(Setting::Tool2);
                                let cur = p.tool2.clone().unwrap_or_default();
                                if let Some(id) = pick(ui, ("optool2", id), tool_w, &cur, true, tr("Flat end mill that removes the bulk (leave empty to skip)")) { p.tool2 = Some(id); changed = true; }
                            });
                            let tool_pd = p.tool2.as_deref().and_then(|id| tool_pd_of(&tools, id));
                            let tool_so = p.tool2.as_deref().and_then(|id| tools_ref.iter().find(|t| t.id == id)).map(|t| t.so);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Pass"));
                                rec(Setting::PassDepth);
                                let mut v = p.pass_depth.or(tool_pd).unwrap_or(dflt(k, Setting::PassDepth));
                                let (lo, hi) = opkind::range(k, Setting::PassDepth);
                                if dl_r(ui, if crate::widgets::inches(ui) { 56.0 } else { 48.0 }, &mut v, lo, hi, "").tip(tr("Maximum depth of a single pass of the clearing and cut-out tool: it goes down in passes of this depth until the full depth is reached")).changed() { p.pass_depth = Some(v); changed = true; }
                                ui.weak(crate::widgets::len_unit(ui));
                                let n = ((p.depth / p.pass_depth.or(tool_pd).unwrap_or(dflt(k, Setting::PassDepth)).max(0.001)) - 1e-9).ceil().max(1.0) as usize;
                                ui.weak(tr_n(n as u64, "{n} layer", "{n} layers"));
                                if p.pass_depth.is_some() && reset_button(ui, tr("Use the tool's pass depth")) { p.pass_depth = None; changed = true; }
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Stepover"));
                                rec(Setting::RoughStepover);
                                let mut v = p.r_so.or(tool_so).unwrap_or(dflt(k, Setting::RoughStepover));
                                let (lo, hi) = opkind::range(k, Setting::RoughStepover);
                                if dv_w(ui, 48.0, &mut v, lo, hi, "") { p.r_so = Some(v); changed = true; }
                                ui.weak("%");
                                if p.r_so.is_some() && reset_button(ui, tr("Use the tool's stepover")) { p.r_so = None; changed = true; }
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Leave"));
                                rec(Setting::RoughLeave);
                                let mut v = p.r_leave.unwrap_or(dflt(k, Setting::RoughLeave));
                                let (lo, hi) = opkind::range(k, Setting::RoughLeave);
                                if dl_w(ui, 48.0, &mut v, lo, hi, "") { p.r_leave = Some(v); changed = true; }
                                ui.weak(crate::widgets::len_unit(ui));
                                ui.weak(tr("left for the finishing step"));
                            });
                            let t0 = p.tool2.as_deref().and_then(|tid| tools_ref.iter().find(|t| t.id == tid));
                            rec(Setting::Custom2);
                            changed |= relief_custom(ui, ("rough_cf", id), &mut p.custom2, t0, lw2, sp, spd);
                        }
                    });
                    // ---- finishing
                    ui.add_space(4.0);
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut on = !p.f_off;
                        rec(Setting::Finish);
                        if crate::widgets::check(ui, &mut on, egui::RichText::new(tr("Finishing")).strong()).tip(tr("Follows the surface line by line, usually with a ball nose")).changed() { p.f_off = !on; changed = true; }
                        if opkind::shows(k, Setting::Tool, p) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Tool"));
                                rec(Setting::Tool);
                                let cur = p.tool.clone();
                                if let Some(id) = pick(ui, ("optool", id), tool_w, &cur, false, tr("Tool that carves the final surface (a ball nose works best)")) { p.tool = id; changed = true; }
                            });
                            let tool_so = tools_ref.iter().find(|t| t.id == p.tool).map(|t| t.so);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Stepover"));
                                rec(Setting::FinishStepover);
                                let mut v = p.f_so.or(tool_so).unwrap_or(dflt(k, Setting::FinishStepover));
                                let (lo, hi) = opkind::range(k, Setting::FinishStepover);
                                if dv_w(ui, 48.0, &mut v, lo, hi, "") { p.f_so = Some(v); changed = true; }
                                ui.weak("%");
                                ui.weak(tr("of the tool diameter"));
                                if p.f_so.is_some() && reset_button(ui, tr("Use the tool's stepover")) { p.f_so = None; changed = true; }
                            });
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw2, tr("Lines"));
                                rec(Setting::FinishLines);
                                let cur = p.f_dir.clone().unwrap_or_else(|| "x".into());
                                let name = |d: &str| match d { "y" => tr("Along Y"), "xy" => tr("Along X, then Y"), _ => tr("Along X") };
                                egui::ComboBox::from_id_source(("fdir", id)).width(150.0).selected_text(name(&cur)).show_ui(ui, |ui| {
                                    for d in ["x", "y", "xy"] {
                                        if ui.selectable_label(cur == d, name(d)).clicked() && cur != d { p.f_dir = if d == "x" { None } else { Some(d.into()) }; changed = true; }
                                    }
                                }).response.on_hover_text(tr("The direction of the finishing lines. Walls that run along the lines come out rougher: choose the other direction, or both (twice the time) for an even surface"));
                            });
                            // rest machining: a smaller ball nose that finishes only what the one above could not reach
                            let main_ball = tools_ref.iter().find(|t| t.id == p.tool).filter(|t| t.shape == "ball").map(|t| t.dia);
                            if let (true, Some(md)) = (opkind::visible(k, Setting::Rest, p, tools_ref), main_ball) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = sp;
                                    rlabel(ui, lw2, tr("Detail"));
                                    rec(Setting::Rest);
                                    let cur = p.rest.as_ref().and_then(|id| tools_ref.iter().find(|t| &t.id == id)).map(|t| clean(&t.name)).unwrap_or_else(|| tr("none").into());
                                    let w = (ui.available_width() - 100.0).max(100.0);
                                    let cur = elide(ui, &cur, w - 30.0);
                                    let (r2, pk2) = crate::toolpick::picker(ui, ("optooldetail", id), w, cur, p.rest.as_deref(), &rack_tools, &job_tools, tools_ref, |t| t.shape == "ball" && t.dia < md - 1e-9);
                                    match pk2 { Some(crate::toolpick::Picked::Tool(t)) => { p.rest = Some(t); changed = true; } Some(crate::toolpick::Picked::Manage) => open_tools = true, None => {} }
                                    r2.tip(tr("A smaller ball nose that finishes only the places the finishing tool could not reach: narrow grooves, fine points and inside corners (rest machining)"));
                                    if p.rest.is_some() && ui.button(tr("Remove")).on_hover_text(tr("Finish everything with the tool above")).clicked() { p.rest = None; changed = true; }
                                });
                                if let (true, Some(dt)) = (opkind::visible(k, Setting::DetailStepover, p, tools_ref), p.rest.as_ref().and_then(|id| tools_ref.iter().find(|t| &t.id == id))) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = sp;
                                        rlabel(ui, lw2, tr("Stepover"));
                                        rec(Setting::DetailStepover);
                                        let mut v = p.d_so.unwrap_or(dt.so);
                                        let (lo, hi) = opkind::range(k, Setting::DetailStepover);
                                        if dv_w(ui, 48.0, &mut v, lo, hi, "") { p.d_so = Some(v); changed = true; }
                                        ui.weak("%");
                                        ui.weak(tr("of the detail tool"));
                                        if p.d_so.is_some() && reset_button(ui, tr("Use the tool's stepover")) { p.d_so = None; changed = true; }
                                    });
                                }
                            }
                            let t0 = tools_ref.iter().find(|t| t.id == p.tool);
                            rec(Setting::Custom);
                            changed |= relief_custom(ui, ("finish_cf", id), &mut p.custom, t0, lw2, sp, spd);
                        }
                    });
                    if p.r_off && p.f_off { ui.add_space(2.0); crate::msg::line(ui, crate::app::Level::Warning, tr("Both steps are off: nothing will be cut.")); }
                } else {
                    // Tool row: the selector takes all the room left of the right-aligned "Ramp in"
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        // an inlay ramps with its flat end mill, so its checkbox is on the Flat row
                        let has_ramp = opkind::shows(k, Setting::Ramp, p) && !opkind::shows(k, Setting::Tool2, p);
                        // the room for "Ramp in" is kept even when it is not shown, so the selector is the same width in every operation
                        let ramp_w = tw_of(ui, tr("Ramp in")) + 30.0;
                        let tool_w = (ui.available_width() - l1 - ramp_w - 3.0 * sp - 8.0).max(100.0);
                        rlabel(ui, l1, tr("Tool"));
                        rec(Setting::Tool);
                        let cur = tools.iter().find(|t| t.id == p.tool).map(|t| clean(&t.name)).unwrap_or_else(|| tr("none").into());
                        let cur = elide(ui, &cur, tool_w - 30.0);
                        let (_, pk) = crate::toolpick::picker(ui, ("optool", id), tool_w, cur, Some(p.tool.as_str()), &rack_tools, &job_tools, &tools, |t| k.tool_fits(t));
                        match pk { Some(crate::toolpick::Picked::Tool(t)) => { p.tool = t; changed = true; } Some(crate::toolpick::Picked::Manage) => open_tools = true, None => {} }
                        if has_ramp {
                            let rest = ui.available_width() - ramp_w;
                            if rest > 0.0 { ui.add_space(rest); }
                            let off = opkind::why_off(k, Setting::Ramp, p);
                            rec_off(Setting::Ramp, off.is_none());
                            changed |= crate::widgets::check_if(ui, off.is_none(), &mut p.ramp, tr("Ramp in"), off.map(tr).unwrap_or_default())
                                .tip(tip_of(k, Setting::Ramp)).changed();
                        }
                    });
                    let main_dia = tools.iter().find(|t| t.id == p.tool).filter(|t| t.shape == "flat").map(|t| t.dia);
                    if let (true, Some(md)) = (opkind::visible(k, Setting::Rest, p, &tools), main_dia) {
                        // rest machining: a smaller flat cutter that clears the corners and narrow parts the main one could not reach
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            let tool_w = (ui.available_width() - l1 - tw_of(ui, tr("Ramp in")) - 30.0 - 3.0 * sp - 8.0).max(100.0);
                            rlabel(ui, l1, tr("Corners"));
                            rec(Setting::Rest);
                            let cur = p.rest.as_ref().and_then(|id| tools.iter().find(|t| &t.id == id)).map(|t| clean(&t.name)).unwrap_or_else(|| tr("leave as they are").into());
                            let cur = elide(ui, &cur, tool_w - 30.0);
                            let (r2, pk2) = crate::toolpick::picker(ui, ("optoolrest", id), tool_w, cur, p.rest.as_deref(), &rack_tools, &job_tools, &tools, |t| t.shape == "flat" && t.dia < md - 1e-9);
                            match pk2 { Some(crate::toolpick::Picked::Tool(t)) => { p.rest = Some(t); changed = true; } Some(crate::toolpick::Picked::Manage) => open_tools = true, None => {} }
                            r2.tip(tr("A smaller flat end mill that clears the corners and narrow parts the tool above cannot reach, after it has cut the pocket (rest machining)"));
                            if p.rest.is_some() && ui.button(tr("Remove")).on_hover_text(tr("Leave the corners as the main tool cuts them")).clicked() { p.rest = None; changed = true; }
                        });
                    }
                    if opkind::shows(k, Setting::Corners, p) {
                        // corner relief: round (default), dogbone (along the bisector), or T-bone (into the longer wall)
                        let has_rest_row = opkind::visible(k, Setting::Rest, p, &tools);
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            let lbl = rlabel(ui, l1, if has_rest_row { "" } else { tr("Corners") });
                            rec(Setting::Corners);
                            if !has_rest_row {
                                lbl.tip(tr("Inside corners: round (default), dogbone or T-bone relief so a square part fits without changing the drawing"));
                            }
                            let cur = match p.corners.as_deref() { Some("dogbone") => 1, Some("tbone") => 2, _ => 0 };
                            let (c, _) = crate::zoomcard::seg3(
                                ui,
                                [tr("Round"), tr("Dogbone"), tr("T-bone")],
                                [
                                    tr("Leave inside corners rounded to the cutter's radius"),
                                    tr("Cut a small relief along the diagonal into each inside corner so a square part fits"),
                                    tr("Cut a small relief straight into the longer wall at each inside corner, leaving the shorter wall untouched"),
                                ],
                                cur,
                            );
                            if let Some(i) = c {
                                let next = match i { 1 => Some("dogbone".to_string()), 2 => Some("tbone".to_string()), _ => None };
                                if p.corners != next { p.corners = next; changed = true; }
                            }
                        });
                    }
                    if opkind::visible(k, Setting::WallLeave, p, &tools) {
                        // stock to leave on the walls in the depth passes, cut to size in a last pass
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, l1, tr("Finish"));
                            rec(Setting::WallLeave);
                            let mut on = p.w_leave.is_some();
                            if crate::widgets::check(ui, &mut on, tr("Finishing pass")).tip(tr("Cut the walls 0.2 mm oversize in the depth passes, then to size in one last pass: cleaner walls and a more accurate size, especially in hard materials")).changed() { p.w_leave = if on { opkind::default(k, Setting::WallLeave) } else { None }; changed = true; }
                            if let Some(v) = p.w_leave.as_mut() {
                                ui.weak(tr("leave"));
                                let (lo, hi) = opkind::range(k, Setting::WallLeave);
                                if dl_w(ui, 48.0, v, lo, hi, "") { changed = true; }
                                ui.weak(crate::widgets::len_unit(ui));
                            }
                        });
                        // how deep each step of the finishing pass goes: it only takes the thin layer left on the walls, so it can go deeper
                        if opkind::visible(k, Setting::FinishPass, p, &tools) {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, l1, "");
                                rec(Setting::FinishPass);
                                let names = [tr("Automatic depth"), tr("Full depth at once"), tr("In steps of")];
                                let cur = match p.f_pass { None => 0, Some(v) if v <= 1e-6 => 1, Some(_) => 2 };
                                let mut pick = cur;
                                egui::ComboBox::from_id_source(("fpass", id)).width(crate::widgets::combo_fit(ui, &names)).selected_text(names[cur]).show_ui(ui, |ui| {
                                    for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut pick, i, *n); }
                                }).response.on_hover_text(tr("How deep each step of the finishing pass goes. It only takes the thin layer the depth passes left on the walls, so it can go much deeper than they did and save time. Automatic: the whole depth at once when the tool's cut length is set and reaches it, otherwise at the depths of the passes before it. Never deeper than the tool's cut length when that is set"));
                                if pick != cur {
                                    p.f_pass = match pick { 0 => None, 1 => Some(0.0), _ => Some(opkind::default_finish_step(p, tools.iter().find(|t| t.id == p.tool).map(|t| t.pd))) };
                                    changed = true;
                                }
                                if let Some(v) = p.f_pass.as_mut().filter(|v| **v > 1e-6) {
                                    let (lo, hi) = opkind::range(k, Setting::FinishPass);
                                    if dl_w(ui, 58.0, v, lo, hi, "") { changed = true; }
                                    ui.weak(crate::widgets::len_unit(ui));
                                }
                            });
                        }
                    }
                    if opkind::shows(k, Setting::Lift, p) {
                        // a pen: down at the paper (or a little into it, for a spring-loaded holder), up a few millimetres between strokes
                        let lw3 = l1;
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, lw3, tr("Pen down"));
                            rec(Setting::Depth);
                            let (lo, hi) = opkind::range(k, Setting::Depth);
                            changed |= dl_r(ui, if crate::widgets::inches(ui) { 56.0 } else { 42.0 }, &mut p.depth, lo, hi, "").tip(tr("How far below Z0 the pen goes. 0 puts the tip on the paper; a spring-loaded pen holder can go a little lower to press")).changed();
                            ui.weak(tr_f("{unit} below Z0", &[("unit", &crate::widgets::len_unit(ui))]));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, lw3, tr("Pen up"));
                            rec(Setting::Lift);
                            let mut v = p.lift.unwrap_or(dflt(k, Setting::Lift));
                            let (lo, hi) = opkind::range(k, Setting::Lift);
                            if dl_r(ui, if crate::widgets::inches(ui) { 56.0 } else { 42.0 }, &mut v, lo, hi, "").tip(tr("How high the pen lifts between strokes. A small lift saves time; it must clear the paper and anything on it")).changed() { p.lift = Some(v); changed = true; }
                            ui.weak(tr_f("{unit} above Z0", &[("unit", &crate::widgets::len_unit(ui))]));
                            if p.lift.is_some() && reset_button(ui, tr("Back to 2 mm")) { p.lift = None; changed = true; }
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, lw3, tr("Repeat"));
                            rec(Setting::Repeat);
                            let mut v = p.repeat.map_or(dflt(k, Setting::Repeat), f64::from);
                            let (lo, hi) = opkind::range(k, Setting::Repeat);
                            if dv_r(ui, 48.0, &mut v, lo, hi, "").tip(tr("How many times the whole drawing is gone over: a darker, more even line from a thin or dry pen. Passes that do not line up exactly make the line a little wider")).changed() { p.repeat = Some(v.round().clamp(lo, hi) as u32); opkind::on_change(k, Setting::Repeat, p); changed = true; }
                            ui.weak(tr_n(p.repeat.unwrap_or(1) as u64, "time", "times"));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, lw3, tr("Rest"));
                            rec(Setting::Dwell);
                            let mut v = p.dwell.unwrap_or(dflt(k, Setting::Dwell));
                            let (lo, hi) = opkind::range(k, Setting::Dwell);
                            if dv_r(ui, 48.0, &mut v, lo, hi, "").tip(tr("How long the pen rests on the paper after it goes down, before the line starts: for gel pens and markers whose ink needs a moment to flow, and for a spring-loaded holder to settle. It is added to every stroke, so many strokes take longer")).changed() { p.dwell = Some(v); opkind::on_change(k, Setting::Dwell, p); changed = true; }
                            ui.weak(tr("s after pen down"));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            rlabel(ui, lw3, tr("Join gaps"));
                            rec(Setting::Join);
                            let mut on = p.join.is_some();
                            if crate::widgets::check(ui, &mut on, tr("under")).tip(tr("When the next stroke starts this close to where the last one ended, the pen stays down and draws a short line across instead of lifting. Saves time with single-line text and dashed lines; the marks it leaves are as long as the gap")).changed() { p.join = if on { opkind::default(k, Setting::Join) } else { None }; changed = true; }
                            if let Some(v) = p.join.as_mut() {
                                let (lo, hi) = opkind::range(k, Setting::Join);
                                changed |= dl_r(ui, 48.0, v, lo, hi, "").changed();
                                ui.weak(crate::widgets::len_unit(ui));
                            }
                        });
                        ui.add_space(4.0);
                        let mut fill = p.hatch.is_some();
                        rec(Setting::Hatch);
                        if crate::widgets::check(ui, &mut fill, tr("Fill closed shapes with lines")).tip(tr("Draws parallel lines across every closed shape, as close together as the pen's line width unless you set it. A shape inside another is left empty")).changed() {
                            p.hatch = if fill { Some(putiacnc_core::model::Hatch::default()) } else { None };
                            changed = true;
                        }
                        let pen_w = tools.iter().find(|t| t.id == p.tool).map(|t| t.dia).unwrap_or(0.4);
                        if let (true, Some(h)) = (opkind::shows(k, Setting::HatchLines, p), p.hatch.as_mut()) {
                            rec(Setting::HatchLines);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw3, tr("Angle"));
                                let (lo, hi) = opkind::range(k, Setting::HatchAngle);
                                changed |= crate::widgets::num_kind(ui,[48.0,ui.spacing().interact_size.y],&mut h.angle,lo,hi,1.0,2,"",crate::widgets::NumberKind::Angle).tip(tr("Direction of the lines: 0 runs along X, 90 along Y")).changed();
                                ui.weak(tr("degrees"));
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, lw3, tr("Spacing"));
                                let mut v = h.gap.unwrap_or(pen_w);
                                let (lo, hi) = opkind::range(k, Setting::HatchGap);
                                if dl_r(ui, 48.0, &mut v, lo, hi, "").tip(tr("Distance between the lines. The pen's own line width makes them just touch; more leaves paper showing (a lighter shade)")).changed() { h.gap = Some(v); changed = true; }
                                ui.weak(crate::widgets::len_unit(ui));
                                if h.gap.is_some() && reset_button(ui, tr("Back to the pen's line width")) { h.gap = None; changed = true; }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                changed |= crate::widgets::check(ui, &mut h.cross, tr("Cross-hatch")).tip(tr("A second set of lines at right angles: darker and more even")).changed();
                                changed |= crate::widgets::check(ui, &mut h.outline, tr("Outline")).tip(tr("Also draw the edge of each shape")).changed();
                            });
                        }
                        if crate::widgets::card_notes(ui) { ui.add_space(2.0); }
                        if crate::widgets::card_notes(ui) { ui.weak(if p.hatch.is_some() { tr("Open lines are drawn as they are. The lines of the fill are joined into a zigzag.") } else { tr("Draws every outline once (an edge two shapes share too). Set Z0 on the surface of the paper.") }); }
                    }
                    if opkind::shows(k, Setting::Tool2, p) {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = sp;
                            // the same width as the Tool selector above, so the two dropdowns line up (the room for "Ramp in" is kept in both)
                            let ramp_w = tw_of(ui, tr("Ramp in")) + 30.0;
                            let tool_w = (ui.available_width() - l1 - ramp_w - 3.0 * sp - 8.0).max(100.0);
                            rlabel(ui, l1, label_for(k, Setting::Tool2, "Flat"));
                            rec(Setting::Tool2);
                            let cur = p.tool2.as_ref().and_then(|id| tools.iter().find(|t| &t.id == id)).map(|t| clean(&t.name)).unwrap_or_else(|| tr("none").into());
                            let cur = elide(ui, &cur, tool_w - 30.0);
                            let (r2, pk2) = crate::toolpick::picker(ui, ("optool2", id), tool_w, cur, p.tool2.as_deref(), &rack_tools, &job_tools, &tools, |t| t.shape == "flat");
                            // (the follow-up, such as a V-carve's flat floor, comes from the core)
                            match pk2 { Some(crate::toolpick::Picked::Tool(t)) => { p.tool2 = Some(t); opkind::on_change(k, Setting::Tool2, p); changed = true; } Some(crate::toolpick::Picked::Manage) => open_tools = true, None => {} }
                            if opkind::can_clear(k, Setting::Tool2) && p.tool2.is_some() && reset_button(ui, tr("No clearing tool: the V-bit cuts the floor too")) { p.tool2 = None; opkind::on_change(k, Setting::Tool2, p); changed = true; }
                            r2.tip(tip_of(k, Setting::Tool2));
                            if opkind::shows(k, Setting::Ramp, p) {
                                let rest = ui.available_width() - ramp_w;
                                if rest > 0.0 { ui.add_space(rest); }
                                rec(Setting::Ramp);
                                changed |= crate::widgets::check(ui, &mut p.ramp, tr("Ramp in")).tip(tip_of(k, Setting::Ramp)).changed();
                            }
                        });
                        if opkind::shows(k, Setting::Fit, p) {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = sp;
                                rlabel(ui, l1, tr("Gap"));
                                rec(Setting::Fit);
                                let mut g = p.fit.unwrap_or(dflt(k, Setting::Fit));
                                let (lo, hi) = opkind::range(k, Setting::Fit);
                                if dl_w(ui, 54.0, &mut g, lo, hi, "") { p.fit = Some(g); changed = true; }
                                ui.weak(crate::widgets::len_unit(ui)).tip(tr("How much smaller the plug is than the pocket, sideways. 0 is a press fit; add a little for glue."));
                                if crate::widgets::card_notes(ui) {
                                    let hint = tr("smaller than the pocket, for glue");
                                    let shown = elide(ui, hint, (ui.available_width() - 8.0).max(30.0));
                                    let r = ui.weak(&shown);
                                    if shown != hint { r.on_hover_text(hint); }
                                }
                            });
                        }
                        if opkind::shows(k, Setting::Piece, p) {
                            // the plug can be cut from a piece of its own (a second G-code file, its own work zero)
                            ui.add_space(2.0);
                            rec(Setting::Piece);
                            let mut on = p.piece.is_some();
                            if ui.horizontal(|ui| { ui.add_space(6.0); crate::widgets::check(ui, &mut on, tr("Cut from a separate piece")).tip(tr("The plug is cut from its own piece of stock, with its own G-code file and work zero. Use it when the plug is another wood than the pocket's.")).changed() }).inner {
                                piece_act = Some((prev_id, id, if on { Some(putiacnc_core::model::PlugPiece { same: true, ..putiacnc_core::pieces::default_piece(&main_stock) }) } else { None }));
                            }
                            if let (true, Some(pc)) = (opkind::shows(k, Setting::PieceStock, p), p.piece.as_mut()) {
                                rec(Setting::PieceStock);
                                let mut moved = false;
                                ui.add_space(2.0);
                                egui::Frame::group(ui.style()).inner_margin(egui::Margin::same(8.0)).show(ui, |ui| {
                                    // the frame adds 12 px (its margins and outline) to the width set here
                                    ui.set_width(ui.available_width() - 12.0);
                                    ui.spacing_mut().item_spacing.x = sp;
                                    // two columns of label + field + unit that share the width; the left labels line up, and so do the right ones
                                    let (la, lb, mm) = (tw_of(ui, tr("Thickness")).max(tw_of(ui, tr("Position X"))).max(tw_of(ui, tr("Material"))).max(tw_of(ui, tr("XY zero"))), tw_of(ui, tr("Position Y")).max(tw_of(ui, tr("Height"))), tw_of(ui, crate::widgets::len_unit(ui)));
                                    let fw = ((ui.available_width() - la - lb - 2.0 * mm - 6.0 * sp) / 2.0).clamp(46.0, 110.0);
                                    // a length field is INCH_EXTRA_W wider in inches than asked (`len`): asked for that much less, the row stays as wide
                                    let fw = if crate::widgets::inches(ui) { fw - crate::widgets::INCH_EXTRA_W } else { fw };
                                    changed |= crate::widgets::check(ui, &mut pc.same, tr("Replaces the main stock")).tip(tr("The main stock is taken off the machine and this piece put in its place: same size and same work zero, so only Z may need setting again. Switch it off to give the piece its own size and zero.")).changed();
                                    ui.add_space(2.0);
                                    let same = pc.same;
                                    let mut col5_x = 0.0_f32;
                                    egui::Grid::new(("plug_piece", id)).num_columns(6).spacing([sp, 6.0]).min_col_width(0.0).show(ui, |ui| {
                                        if !same {
                                            rlabel(ui, la, tr("Width")); changed |= dl_w(ui, fw, &mut pc.w, 1.0, 10000.0, ""); ui.weak(crate::widgets::len_unit(ui));
                                            rlabel(ui, lb, tr("Height")); let r = ui.scope(|ui| dl_w(ui, fw, &mut pc.h, 1.0, 10000.0, "")); col5_x = r.response.rect.min.x; changed |= r.inner; ui.weak(crate::widgets::len_unit(ui)); ui.end_row();
                                        }
                                        rlabel(ui, la, tr("Thickness")); changed |= dl_w(ui, fw, &mut pc.t, 0.1, 1000.0, ""); ui.weak(crate::widgets::len_unit(ui)); ui.end_row();
                                        rlabel(ui, la, tr("Position X"));
                                        moved |= dl_w(ui, fw, &mut pc.x, -100000.0, 100000.0, ""); ui.weak(crate::widgets::len_unit(ui));
                                        rlabel(ui, lb, tr("Position Y")); moved |= dl_w(ui, fw, &mut pc.y, -100000.0, 100000.0, ""); ui.weak(crate::widgets::len_unit(ui)); ui.end_row();
                                    });
                                    if !same {
                                    ui.add_space(4.0);
                                    // the XY picker with the Z zero beside it, as in the Stock section; the Z labels end where the right-hand labels above end,
                                    // and the Z fields start where the right-hand fields above start
                                    ui.horizontal_top(|ui| {
                                        rlabel(ui, la, tr("XY zero"));
                                        changed |= xy_picker(ui, &mut pc.zr);
                                        let gap = col5_x - sp - lb - ui.next_widget_position().x;
                                        ui.add_space(gap.max(6.0));
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 6.0;
                                            rlabel(ui, lb, tr("Z zero"));
                                            if pc.zm != "top" { rlabel(ui, lb, "Z0"); }
                                        });
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 6.0;
                                            let (c, _) = combo_w2(ui, fw + 10.0, &format!("plug_zm{id}"), &mut pc.zm, PIECE_ZMODES, "", tr("Where Z0 is measured from on this piece: its top surface, or a height above its bottom"));
                                            changed |= c;
                                            if pc.zm != "top" { ui.horizontal(|ui| { changed |= dl_w(ui, fw, &mut pc.zh, 0.0, 1000.0, ""); ui.weak(crate::widgets::len_unit(ui)); }); }
                                        });
                                    });
                                    }
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        rlabel(ui, la, tr("Material"));
                                        if !MATERIALS.iter().any(|(k, _)| *k == pc.mat) { pc.mat = "wood".into(); }
                                        let mat_w = crate::widgets::combo_fit(ui, &MATERIALS.iter().map(|(_, l)| *l).collect::<Vec<_>>()) + 10.0;
                                        let (c, _) = combo_w2(ui, mat_w, &format!("plug_mat{id}"), &mut pc.mat, MATERIALS, "", tr("How the piece looks in the drawing and the 3D preview"));
                                        changed |= c;
                                    });
                                });
                                if moved { piece_act = Some((prev_id, id, Some(pc.clone()))); }
                            }
                        }
                    }
                    // depth, per-operation pass depth (no override = the tool's own value) and the resulting pass count
                    if opkind::shows(k, Setting::PassDepth, p) {
                    let inlay = k.pass_from_tool2();
                    // an inlay clears and cuts out with its second tool, so the pass depth is that tool's
                    let tool_pd = if inlay { p.tool2.as_deref().and_then(|id| tool_pd_of(&tools, id)).or_else(|| tool_pd_of(&tools, &p.tool)) } else { tool_pd_of(&tools, &p.tool) };
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        // the row fills the panel: both fields share what the fixed parts leave over
                        let (w_mm, w_pass, w_cnt, w_rst) = (tw_of(ui, crate::widgets::len_unit(ui)), tw_of(ui, tr("Pass")), tw_of(ui, tr("00 passes")), 28.0);
                        // short fields; whatever width is left is shared out as gaps between the three groups
                        // as wide as the fields can usefully be (in inches: a value like 12.3456 at full size)
                        // (in mm room for a value like 17.55 at full size: a narrower field shrinks the text of a decimal until it is hard to read)
                        let fw0: f32 = if crate::widgets::inches(ui) { 64.0 } else { 58.0 };
                        // in a language with longer words the fields give way a little, rather than the row pushing the card wider than the panel
                        let mut rest = l1 + w_pass + 2.0 * w_mm + w_cnt + w_rst + 7.0 * sp;
                        let mut sp = sp;
                        if rest + 2.0 * 30.0 + 8.0 > (ui.available_width() - 16.0) { sp = 4.0; ui.spacing_mut().item_spacing.x = sp; rest = l1 + w_pass + 2.0 * w_mm + w_cnt + w_rst + 7.0 * sp; }
                        // a length field is INCH_EXTRA_W wider in inches than asked (`len`): every width below is what is asked, and the sums
                        // count the extra
                        let ex = if crate::widgets::inches(ui) { crate::widgets::INCH_EXTRA_W } else { 0.0 };
                        let fw = (fw0 - ex).min((((ui.available_width() - 8.0) - rest - 2.0 * ex - 8.0) / 2.0).max(26.0));
                        // in inches the values are longer: where the row has the room (short words), the two fields share all of it, up to
                        // what a value like 12.3456 needs
                        let avail = ui.available_width();
                        let room = |rest: f32| (((avail - 8.0) - rest - 2.0 * ex - 8.0) / 2.0).min(64.0 - ex);
                        let mut grow = room(rest);
                        // not enough with the usual gaps: closer items give the fields the rest
                        if ex > 0.0 && sp >= 8.0 && grow < 64.0 - ex {
                            let rest5 = l1 + w_pass + 2.0 * w_mm + w_cnt + w_rst + 7.0 * 5.0;
                            // (with a scroll bar beside the cards the row is a little shorter: closer items help even when they do not reach full size)
                            if room(rest5) > grow { sp = 5.0; ui.spacing_mut().item_spacing.x = sp; rest = rest5; grow = room(rest); }
                        }
                        let fw = if ex > 0.0 { fw.max(grow) } else { fw };
                        let fixed = rest + 2.0 * (fw + ex);
                        let gap = (((ui.available_width() - 8.0) - fixed) / 2.0).max(4.0);
                        rlabel(ui, l1, tr("Depth"));
                        rec(Setting::Depth);
                        if sp < 8.0 { ui.add_space(4.0); }
                        let (lo, hi) = opkind::range(k, Setting::Depth);
                        changed |= dl_w(ui, fw, &mut p.depth, lo, hi, "");
                        ui.weak(crate::widgets::len_unit(ui));
                        ui.add_space(gap);
                        let pass_tip = tip_of(k, Setting::PassDepth);
                        ui.label(label_for(k, Setting::PassDepth, "Pass")).tip(pass_tip);
                        rec(Setting::PassDepth);
                        let mut v = p.pass_depth.or(tool_pd).unwrap_or(dflt(k, Setting::PassDepth));
                        let (lo, hi) = opkind::range(k, Setting::PassDepth);
                        if dl_r(ui, fw, &mut v, lo, hi, "").tip(pass_tip).changed() {
                            p.pass_depth = if tool_pd.is_some_and(|t| (t - v).abs() < 1e-9) { None } else { Some(v) };
                            changed = true;
                        }
                        ui.weak(crate::widgets::len_unit(ui));
                        ui.add_space(gap - sp.min(gap));
                        ui.allocate_ui_with_layout(egui::vec2(w_rst, ui.spacing().interact_size.y), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if p.pass_depth.is_some() && reset_button(ui, tr("Use the tool's pass depth")) { p.pass_depth = None; changed = true; }
                        });
                        let pd = p.pass_depth.or(tool_pd).unwrap_or(dflt(k, Setting::PassDepth)).max(0.001);
                        let n = ((p.depth / pd) - 1e-9).ceil().max(1.0) as usize;
                        ui.allocate_ui_with_layout(egui::vec2(w_cnt, ui.spacing().interact_size.y), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match k.pass_count() {
                                Some(PassCount::Pecks) => { ui.weak(tr_n(n as u64, "{n} peck", "{n} pecks")); }
                                Some(PassCount::Passes) => { ui.weak(tr_n(n as u64, "{n} pass", "{n} passes")); }
                                None => {}
                            }
                        });
                    });
                    }
                }
                if opkind::shows(k, Setting::Flat, p) {
                    // the flat floor: the V-bit carves the sloped edges down to this depth, the flat end mill clears the floor inside
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = sp;
                        rlabel(ui, l1, tr("Flat depth")).tip(tr("How deep the flat floor is. Below it nothing is cut; the V-bit's edges slope down to it"));
                        rec(Setting::Flat);
                        let mut v = p.flat.unwrap_or(p.depth).min(p.depth);
                        let (lo, hi) = opkind::range(k, Setting::Flat);
                        let r = dl_w(ui, if crate::widgets::inches(ui) { 56.0 } else { 42.0 }, &mut v, lo, hi, "");
                        if r { p.flat = Some(v); changed = true; }
                        ui.weak(crate::widgets::len_unit(ui));
                        if p.flat.is_some() && reset_button(ui, tr("Back to the full depth")) { p.flat = None; changed = true; }
                    });
                    // on a line of its own, so it wraps instead of running out of the card
                    if p.tool2.is_none() && p.flat.is_some() { ui.weak(tr("No flat end mill is chosen under \"Clear with\": the V-bit cuts the floor too.")); }
                    else if p.tool2.is_some() && p.flat.is_none() { ui.weak(tr("Set a flat depth to use the clearing tool.")); }
                }
                let clearing_tool = opkind::clearing_tool(p, &tools);
                if let (true, Some(tool)) = (opkind::visible(k, Setting::FlatPass, p, &tools), clearing_tool) {
                    let tip = tr("Maximum depth per pass for the flat end mill. By default it uses the tool’s limit and any lower V-bit pass override.");
                    let mut pass = p.vcarve_clear_pass(tool);
                    ui.horizontal(|ui| {
                        let label = tr("Clearing pass");
                        rlabel(ui, l1.max(tw_of(ui, label)), label).tip(tip);
                        rec(Setting::FlatPass);
                        let (lo, hi) = opkind::range(k, Setting::FlatPass);
                        if dl_r(ui, 58.0, &mut pass, tool.pd.min(lo), hi.min(tool.pd), "").tip(tip).changed() {
                            p.flat_pass = Some(pass);
                            changed = true;
                        }
                        ui.weak(crate::widgets::len_unit(ui));
                        if p.flat_pass.is_some() && reset_button(ui, tr("Use the default clearing pass depth")) {
                            p.flat_pass = None;
                            changed = true;
                        }
                    });
                }
                if p.depth > stock_t + 1e-6 && !k.is_pen() {
                    ui.add_space(2.0);
                    let col = crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode);
                    crate::checkui::warn_line(ui, col, &tr_f("Depth is more than the stock thickness ({t} mm): the cutter would go through into the spoilboard.", &[("t", &stock_t)]));
                }
                if opkind::shows(k, Setting::FluteProfile, p) {
                    ui.add_space(4.0);
                    rec(Setting::FluteProfile);
                    let pass = p.pass_depth.or_else(|| tool_pd_of(&tools, &p.tool)).unwrap_or(dflt(k, Setting::PassDepth));
                    changed |= super::flutecard::profile(ui, id, p, flute_len, pass, l1, sp);
                }
                ui.add_space(2.0);
                if opkind::shows(k, Setting::Tabs, p) {
                    rec(Setting::Tabs);
                    changed |= ui.horizontal(|ui| { ui.add_space(6.0); crate::widgets::check(ui, &mut p.tabs, tr("Holding tabs")).changed() }).inner;
                    if opkind::shows(k, Setting::TabLayout, p) {
                      rec(Setting::TabLayout);
                      ui.indent(("tab_opts", id), |ui| {
                        let manual = p.tab_pts.is_some();
                        ui.horizontal(|ui| {
                            ui.label(tr("Placement")).tip(tr("Automatic spaces the tabs evenly; manual lets you put each one where you want it"));
                            let (c, _) = crate::zoomcard::seg2(ui, [tr("Automatic"), tr("Manual")], ["", tr("Starts from the evenly spaced tabs, which you can then move, add or remove")], manual as usize);
                            if c == Some(0) && manual {
                                p.tab_pts = None;
                                part_tabs_act = Some((id, None));
                                if *tab_edit == Some(id) { *tab_edit = None; }
                                changed = true;
                            }
                            if c == Some(1) && !manual {
                                let n = p.tab_n.unwrap_or(dflt(k, Setting::TabCount)).round().max(1.0) as usize;
                                p.tab_pts = Some(shapes::auto_tabs(loops, id, n));
                                // the Parts' shapes start from evenly spaced tabs too, held by the Part for every instance
                                part_tabs_act = Some((id, Some(n)));
                                changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            let (mut n, mut w, mut h) = (p.tab_n.unwrap_or(dflt(k, Setting::TabCount)), p.tab_w.unwrap_or(dflt(k, Setting::TabWidth)), p.tab_h.unwrap_or(dflt(k, Setting::TabHeight)));
                            let (n_lo, n_hi) = opkind::range(k, Setting::TabCount);
                            // short fields; the spare width is shared out as gaps between the groups
                            let sp = 5.0;
                            ui.spacing_mut().item_spacing.x = sp;
                            // what the fields are asked for; in inches a length field is INCH_EXTRA_W wider (`len`), counted in `fixed`
                            let ex = if crate::widgets::inches(ui) { crate::widgets::INCH_EXTRA_W } else { 0.0 };
                            let fw = if crate::widgets::inches(ui) { 56.0 - ex } else { 42.0 };
                            let groups = if manual { 2.0 } else { 3.0 };
                            let labels = tw_of(ui, tr("Width")) + tw_of(ui, tr("Height")) + if manual { 0.0 } else { tw_of(ui, tr("Count")) };
                            let fixed = labels + (groups - if manual { 0.0 } else { 1.0 }) * fw + 30.0 * if manual { 0.0 } else { 1.0 } + 17.0 * if manual { 0.0 } else { 1.0 } + 2.0 * tw_of(ui, crate::widgets::len_unit(ui)) + (3.0 * groups + 0.0) * sp + 2.0 * ex;
                            // with all three fields the spare width is spread between them; with two they sit together
                            // in a language with longer words the two fields give way a little, rather than the row running past the card
                            let over = fixed - ui.available_width();
                            let (fw, fixed) = if over > 0.0 { let dd = ((over + 2.0) / 2.0).min(fw - 24.0).max(0.0); (fw - dd, fixed - 2.0 * dd) } else { (fw, fixed) };
                            let gap = if manual { 24.0 } else { ((ui.available_width() - fixed) / (groups - 1.0)).max(4.0) };
                            if !manual {
                                ui.label(tr("Count")).tip(tr("Number of holding tabs, spread evenly along the outline"));
                                if dv_w(ui, 30.0, &mut n, n_lo, n_hi, "") { p.tab_n = Some(n.round()); changed = true; }
                                ui.spacing_mut().item_spacing.x = 1.0;
                                if spin_arrows(ui, &mut n, n_lo, n_hi) { p.tab_n = Some(n.round()); changed = true; }
                                ui.spacing_mut().item_spacing.x = sp;
                                ui.add_space(gap);
                            }
                            let wl = ui.label(tr("Width")).tip(tr("Length of each tab along the outline"));
                            let (lo, hi) = opkind::range(k, Setting::TabWidth);
                            let wr = dl_r(ui, fw, &mut w, lo, hi, "");
                            if wr.changed() { p.tab_w = Some(w); changed = true; }
                            ui.weak(crate::widgets::len_unit(ui));
                            ui.add_space(gap);
                            let hl = ui.label(tr("Height")).tip(tr("How tall each tab is, measured up from the bottom of the cut"));
                            let (lo, hi) = opkind::range(k, Setting::TabHeight);
                            let hr = dl_r(ui, fw, &mut h, lo, hi, "");
                            if hr.changed() { p.tab_h = Some(h); changed = true; }
                            // the helical entry's Circle and Angle sit below as a grid with Width and Height: the right edges of the labels, the left
                            // edges and the widths of the fields
                            ui.data_mut(|x| x.insert_temp(egui::Id::new(("tab_columns", id)), [(wl.rect.max.x, wr.rect.min.x, wr.rect.width()), (hl.rect.max.x, hr.rect.min.x, hr.rect.width())]));
                            ui.weak(crate::widgets::len_unit(ui));
                        });
                        if let Some(tp) = p.tab_pts.as_mut() {
                            ui.horizontal(|ui| {
                                let editing = *tab_edit == Some(id);
                                let (label, tip) = if editing { (tr("Done"), tr("Stop placing tabs (Esc)")) } else { (tr("Place tabs"), tr("Click on the outline in the drawing to add tabs; drag to move them, right-click to remove")) };
                                if icon_text_button(ui, if editing { Icon::Check } else { Icon::Add }, label, tip, None).clicked() {
                                    *tab_edit = if editing { None } else { Some(id) };
                                    d.act = id;
                                }
                                ui.weak(tr_n((tp.len() + held_tabs) as u64, "{n} tab", "{n} tabs"));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.add_space(6.0);
                                    if (!tp.is_empty() || held_tabs > 0) && ui.button(tr("Clear")).tip(tr("Remove all tabs of this operation")).clicked() { tp.clear(); part_tabs_act = Some((id, None)); changed = true; }
                                });
                            });
                        }
                      });
                    }
                }
                // the options most jobs never touch sit behind one toggle (one for every card); an option that is on always shows
                let adv = {
                    let n_on = opkind::advanced_on(p, &tools);
                    #[cfg(test)] CARD_ROWS.with(|r| r.borrow_mut().2 = n_on);
                    let mut adv = crate::widgets::op_advanced(ui.ctx());
                    let r = ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        let text = if n_on > 0 && !adv { tr_n(n_on as u64, "Advanced options ({n} on)", "Advanced options ({n} on)") } else { tr("Advanced options").to_string() };
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(tw(ui, &text) + 20.0, 20.0), egui::Sense::click());
                        let col = if resp.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
                        paint_icon(ui.painter(), if adv { Icon::ChevD } else { Icon::ChevR }, egui::pos2(rect.min.x + 7.0, rect.center().y), col, 0.5);
                        ui.painter().text(egui::pos2(rect.min.x + 18.0, rect.center().y), egui::Align2::LEFT_CENTER, &text, egui::TextStyle::Body.resolve(ui.style()), col);
                        resp
                    }).inner.tip(tr("Show or hide the options most jobs do not need: helical entry, clearing strategy, slowing in corners, lead-in, air cut, a pause afterwards and this operation's own feeds and speeds. An option that is on is always shown. The choice is the same for every operation"));
                    if r.clicked() { adv = !adv; crate::widgets::set_op_advanced(ui.ctx(), adv); }
                    adv
                };
                if row_on(p, Setting::FlutePattern, &tools, adv) {
                    rec(Setting::FlutePattern);
                    let t0 = tools.iter().find(|t| t.id == p.tool);
                    changed |= super::flutecard::pattern(ui, id, p, t0, flute_len, l1, sp);
                }
                if row_on(p, Setting::FlatStock, &tools, adv) {
                    let tip = tr("Sideways stock the end mill leaves for the V-bit to finish along the sloped walls.");
                    let mut stock = p.vcarve_wall_stock();
                    ui.horizontal(|ui| {
                        let label = tr("Wall stock");
                        rlabel(ui, l1.max(tw_of(ui, label)), label).tip(tip);
                        rec(Setting::FlatStock);
                        let (lo, hi) = opkind::range(k, Setting::FlatStock);
                        if dl_r(ui, 58.0, &mut stock, lo, hi, "").tip(tip).changed() {
                            p.flat_stock = Some(stock);
                            opkind::on_change(k, Setting::FlatStock, p);
                            changed = true;
                        }
                        ui.weak(crate::widgets::len_unit(ui));
                        if p.flat_stock.is_some() && reset_button(ui, tr("Clear without leaving wall stock")) {
                            p.flat_stock = None;
                            changed = true;
                        }
                    });
                }
                if row_on(p, Setting::FlatCusp, &tools, adv) {
                    let tip = tr("Maximum ridge height left by a sharp V-bit when clearing a flat floor.");
                    let default_cusp = if clearing_tool.is_some() { 0.065 } else { 0.12 };
                    let mut cusp = p.vcarve_floor_cusp().unwrap_or(default_cusp);
                    ui.horizontal(|ui| {
                        let label = tr("Floor cusp");
                        rlabel(ui, l1.max(tw_of(ui, label)), label).tip(tip);
                        rec(Setting::FlatCusp);
                        let (lo, hi) = opkind::range(k, Setting::FlatCusp);
                        if dl_r(ui, 58.0, &mut cusp, lo, hi, "").tip(tip).changed() {
                            p.flat_cusp = Some(cusp);
                            opkind::on_change(k, Setting::FlatCusp, p);
                            changed = true;
                        }
                        ui.weak(crate::widgets::len_unit(ui));
                        if p.flat_cusp.is_some() && reset_button(ui, tr("Use default floor finish tolerance")) {
                            p.flat_cusp = None;
                            changed = true;
                        }
                    });
                }
                if row_on(p, Setting::Helix, &tools, adv) {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        // not with a lead-in arc, which already enters the cut gently
                        let off = opkind::why_off(k, Setting::Helix, p);
                        rec_off(Setting::Helix, off.is_none());
                        changed |= crate::widgets::check_if(ui, off.is_none(), &mut p.helix, tr("Helical entry"), off.map(tr).unwrap_or_default())
                            .tip(tip_of(k, Setting::Helix)).changed();
                        if p.helix {
                            let (mut d, mut a) = (p.helix_d.unwrap_or(dflt(k, Setting::HelixCircle)), p.helix_a.unwrap_or(dflt(k, Setting::HelixAngle)));
                            // a label and a field in the column of the tab row's Width or Height (when the tabs are on and the labels before leave room),
                            // else one after the other; returns the field's width
                            let cols = if p.tabs { ui.data(|x| x.get_temp::<[(f32, f32, f32); 2]>(egui::Id::new(("tab_columns", id)))) } else { None };
                            // the same space between a label and its field as in the tab row, or the fields would sit a little off the columns
                            if cols.is_some() { ui.spacing_mut().item_spacing.x = 5.0; }
                            let column = |ui: &mut Ui, k: usize, label: &str, dflt: f32| -> f32 {
                                let Some(c) = cols.map(|c| c[k]) else { ui.add_space(10.0); ui.label(label); return dflt };
                                let gap = c.0 - tw(ui, label) - ui.next_widget_position().x;
                                if gap > 0.0 { ui.add_space(gap); }
                                ui.label(label);
                                let gap = c.1 - ui.next_widget_position().x;
                                if gap > 0.0 { ui.add_space(gap); }
                                c.2
                            };
                            let cw = column(ui, 0, tr("Circle"), 46.0);
                            let (lo, hi) = opkind::range(k, Setting::HelixCircle);
                            if dv_w(ui, cw, &mut d, lo, hi, "") { p.helix_d = Some(d); changed = true; }
                            ui.weak("%");
                            let aw = column(ui, 1, tr("Angle"), 36.0);
                            let (lo, hi) = opkind::range(k, Setting::HelixAngle);
                            if crate::widgets::num_kind(ui,[aw,ui.spacing().interact_size.y],&mut a,lo,hi,1.0,2,"",crate::widgets::NumberKind::Angle).changed() { p.helix_a = Some(a); changed = true; }
                            ui.weak("°");
                        }
                    });
                }
                if row_on(p, Setting::Clearing, &tools, adv) {
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        ui.label(tr("Clearing"));
                        rec(Setting::Clearing);
                        let cur = if p.adaptive { 1 } else if p.troch { 2 } else { 0 };
                        let names = [tr("Rings"), tr("Adaptive"), tr("Trochoidal")];
                        let tips = [tr("Rings from the wall inwards, a stepover apart"), tr("A light stepover and the corners of the inner rings rounded, so the tool meets about the same amount of material all along the path. Gentler on the tool and the machine, and it can cut at full flute depth with a larger pass depth. More rings, so more moves"), tr("The ring along the wall is cut as a string of small loops, so the tool is never buried in the full width of the slot. For narrow slots, hard material and small bits; the file has many short moves")];
                        let mut pick = cur;
                        egui::ComboBox::from_id_source(("clearing", id)).width(110.0).selected_text(names[cur]).show_ui(ui, |ui| {
                            for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut pick, i, *n).on_hover_text(tips[i]); }
                        });
                        if pick != cur { p.adaptive = pick == 1; p.troch = pick == 2; changed = true; }
                        if opkind::shows(k, Setting::Adaptive, p) {
                            rec(Setting::Adaptive);
                            let mut a = p.adaptive_so.unwrap_or(dflt(k, Setting::Adaptive));
                            ui.add_space(10.0);
                            ui.label(tr("Stepover"));
                            let (lo, hi) = opkind::range(k, Setting::Adaptive);
                            if dv_w(ui, 38.0, &mut a, lo, hi, "") { p.adaptive_so = Some(a); changed = true; }
                            ui.weak("%");
                        }
                        if opkind::shows(k, Setting::Trochoidal, p) {
                            rec(Setting::Trochoidal);
                            let mut a = p.troch_so.unwrap_or(dflt(k, Setting::Trochoidal));
                            ui.add_space(10.0);
                            ui.label(tr("Step"));
                            let (lo, hi) = opkind::range(k, Setting::Trochoidal);
                            if dv_w(ui, 44.0, &mut a, lo, hi, "") { p.troch_so = Some(a); changed = true; }
                            ui.weak("%");
                        }
                    });
                }
                if row_on(p, Setting::CornerSlow, &tools, adv) {
                    ui.horizontal(|ui| {
                        rec(Setting::CornerSlow);
                        let mut on = p.cslow.is_some();
                        ui.add_space(6.0);
                        if crate::widgets::check(ui, &mut on, tr("Slow down in tight corners")).tip(tr("Cuts at a lower feed just before and after a sharp corner, where the tool is buried deeper in the material than along a straight edge: less chatter, gentler on thin bits")).changed() {
                            p.cslow = if on { opkind::default(k, Setting::CornerSlow) } else { None };
                            changed = true;
                        }
                        if let Some(v) = p.cslow.as_mut() {
                            ui.add_space(10.0);
                            ui.label(tr("Feed"));
                            let (lo, hi) = opkind::range(k, Setting::CornerSlow);
                            if dv_w(ui, 44.0, v, lo, hi, "") { changed = true; }
                            ui.weak("%");
                        }
                    });
                }
                if row_on(p, Setting::Lead, &tools, adv) {
                    ui.horizontal(|ui| {
                        rec(Setting::Lead);
                        let mut on = p.lead.is_some();
                        ui.add_space(6.0);
                        if crate::widgets::check(ui, &mut on, tr("Lead-in / out")).tip(tr("Enters and leaves the cut along an arc on the waste side, so the tool does not plunge on the line or leave a mark where it stops")).changed() {
                            let dia = tools.iter().find(|t| t.id == p.tool).map(|t| t.dia);
                            p.lead = if on { Some(opkind::default_lead(dia)) } else { None };
                            changed = true;
                        }
                        if let Some(r) = p.lead.as_mut() {
                            ui.add_space(10.0);
                            ui.label(tr("Radius"));
                            let (lo, hi) = opkind::range(k, Setting::Lead);
                            if dl_w(ui, if crate::widgets::inches(ui) { 56.0 } else { 42.0 }, r, lo, hi, "") { changed = true; }
                            ui.weak(crate::widgets::len_unit(ui));
                        }
                    });
                }
                if row_on(p, Setting::Air, &tools, adv) { rec(Setting::Air); changed |= ui.horizontal(|ui| { ui.add_space(6.0); crate::widgets::check(ui, &mut p.air, label_for(k, Setting::Air, "Air cut (run without cutting)")).tip(tr("Runs this operation 10 mm above the stock (more for an operation deeper than 8 mm, so it never touches the stock) to check the movements")).changed() }).inner; }
                if row_on(p, Setting::Pause, &tools, adv) {
                    rec(Setting::Pause);
                    let mut on = p.pause.is_some();
                    if ui.horizontal(|ui| { ui.add_space(6.0); crate::widgets::check(ui, &mut on, tr("Pause afterwards")).tip(tr("When this operation is done the tool lifts, the spindle stops and the program waits until you resume it: flip the stock, move a clamp, clear the chips.")).changed() }).inner {
                        p.pause = if on { Some(String::new()) } else { None };
                        changed = true;
                    }
                    if let Some(msg) = p.pause.as_mut() {
                        ui.horizontal(|ui| {
                            ui.add_space(26.0);
                            changed |= ui.add(egui::TextEdit::singleline(msg).hint_text(tr("Message, e.g. Flip the stock")).desired_width((ui.available_width() - 22.0).max(60.0))).changed();
                        });
                    }
                }
                // this operation's own spindle speed, feeds and stepover: one block for the tool, and for an inlay (or a V-carve with a flat floor) one for each of its two tools
                // (a relief's custom feeds sit in its steps above, not behind Advanced options)
                if opkind::group(k, Setting::Custom) == Group::Advanced && row_on(p, Setting::Custom, &tools, adv) {
                    rec(Setting::Custom);
                    let two = opkind::two_tools(p);
                    let mut on = p.custom.is_some() || p.custom2.is_some();
                    if ui.horizontal(|ui| { ui.add_space(6.0); crate::widgets::check(ui, &mut on, tr("Custom feeds and speeds")).tip(tr("Use other spindle speed, feeds and stepover than the tool's for this operation only. Values you leave alone keep following the tool.")).changed() }).inner {
                        p.custom = if on { Some(putiacnc_core::model::CustomFeeds::default()) } else { None };
                        opkind::on_change(k, Setting::Custom, p);
                        changed = true;
                    }
                    if on {
                        let accent = if ui.visuals().dark_mode { { let c = ui.visuals().hyperlink_color; let m = |a: u8| a + ((255 - a as u16) / 2) as u8; Color32::from_rgb(m(c.r()), m(c.g()), m(c.b())) } } else { ui.visuals().hyperlink_color };
                        let t1 = tools.iter().find(|t| t.id == p.tool).cloned();
                        let t2 = p.tool2.as_ref().and_then(|tid| tools.iter().find(|t| &t.id == tid)).cloned();
                        // numbers from the material: filled in as this operation's own values, to be changed freely
                        let rigid = putiacnc_core::feeds::Rigidity::parse(machine_now.as_ref().map(|m| m.rigid.as_str()).unwrap_or(""));
                        let mat = putiacnc_core::feeds::material(&cut_mat);
                        ui.indent(("cfs_sug", id), |ui| {
                            ui.horizontal(|ui| {
                                let r = ui.add_enabled(mat.is_some() && t1.is_some(), egui::Button::new(match mat { Some(m) => tr_f("Suggest for {material}", &[("material", &putiacnc_core::i18n::tr_dyn(m.label).split(" (").next().unwrap_or_default().to_lowercase())]), None => tr("Suggest from material").into() })).on_disabled_hover_text(if mat.is_none() { tr("Choose the stock material first (Stock panel)") } else { tr("Choose a tool first") });
                                let r = if mat.is_none() { r.on_disabled_hover_text(tr("Choose what you are cutting under Material in the Stock section first")) } else { r.on_hover_text(tr("Fills in spindle speed, feed, plunge and stepover (and the depth per pass) from the material, the tool and how stiff the machine is. A starting point for a test cut: change any value afterwards")) };
                                if r.clicked() {
                                    let fill = |cf: &mut Option<putiacnc_core::model::CustomFeeds>, t0: &putiacnc_core::model::Tool| -> Option<putiacnc_core::feeds::Suggestion> {
                                        let s = putiacnc_core::feeds::suggest(&cut_mat, t0, rigid, machine_now.as_ref())?;
                                        *cf = Some(putiacnc_core::model::CustomFeeds { rpm: Some(s.rpm), feed: Some(s.feed), plunge: Some(s.plunge), so: Some(s.so) });
                                        Some(s)
                                    };
                                    if let Some(t0) = t1.as_ref() {
                                        if let Some(s) = fill(&mut p.custom, t0) {
                                            // the depth per pass belongs to the cutting tool: not to a V-bit or a drill
                                            if let (Some(v), true) = (s.pass, k.suggestion_sets_pass()) { p.pass_depth = Some(v); }
                                        }
                                    }
                                    if let Some(t0) = t2.as_ref() { fill(&mut p.custom2, t0); }
                                    changed = true;
                                }
                            });
                            // what the values make of the chip, against what is usual for this material
                            if let (Some(m), Some(t0)) = (mat, t1.as_ref()) {
                                let asked = p.custom.as_ref().map(|cf| cf.apply(t0)).unwrap_or_else(|| t0.clone());
                                let held = machine_now.as_ref().map(|mc| mc.hold(&asked)).unwrap_or(asked);
                                if let (Some(c), Some((lo, hi))) = (putiacnc_core::toollib::chip_load(&held), putiacnc_core::feeds::chip_range(&cut_mat, t0, rigid)) {
                                    let (word, col) = if c < lo * 0.9 { (tr("light: it may rub and heat the cutter"), None) } else if c > hi * 1.1 { (tr("heavy: more strain on the cutter and the machine"), Some(true)) } else { (tr("in the usual range"), None) };
                                    let line = tr_f("Chip load {c} mm per tooth, {word} (usual in {material}: {lo} to {hi})", &[("c", &format!("{:.3}", c)), ("word", &word), ("material", &putiacnc_core::i18n::tr_dyn(m.label).split(" (").next().unwrap_or_default().to_lowercase()), ("lo", &format!("{:.3}", lo)), ("hi", &format!("{:.3}", hi))]);
                                    match col { Some(_) => { crate::checkui::warn_line(ui, crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode), &line); } None => { ui.weak(line); } }
                                }
                                if let Some(s) = putiacnc_core::feeds::suggest(&cut_mat, t0, rigid, machine_now.as_ref()) {
                                    for n in s.notes.iter().filter(|n| n.as_str() != putiacnc_core::feeds::starting_point_note()) { ui.add(egui::Label::new(egui::RichText::new(n).weak()).wrap(true)); }
                                }
                            }
                        });
                        ui.indent(("cfs_opts", id), |ui| {
                            if let (Some(cf), Some(t0)) = (p.custom.as_mut(), t1.as_ref()) {
                                if two { ui.label(egui::RichText::new(tr_f("V-bit: {name}", &[("name", &clean(&t0.name))])).weak()); }
                                changed |= custom_rows(ui, ("cfs", id), cf, t0, l1, sp, accent, spd, true);
                            }
                            if let (Some(cf), Some(t0)) = (p.custom2.as_mut(), t2.as_ref()) {
                                ui.add_space(4.0);
                                ui.label(egui::RichText::new(tr_f("Flat end mill: {name}", &[("name", &clean(&t0.name))])).weak());
                                changed |= custom_rows(ui, ("cfs2", id), cf, t0, l1, sp, accent, spd, true);
                            }
                        });
                    }
                }
                ui.add_space(4.0);
                if k.is_pen() {
                    if let Some(t0) = tools.iter().find(|t| t.id == p.tool) {
                        ui.weak(tr_f("Pen · line {line} · draws at {feed} · pen down at {plunge}", &[("line", &putiacnc_core::toollib::fmt_dia(t0.dia, &t0.sys, true)), ("feed", &crate::widgets::fmt_speed(ui, t0.feed)), ("plunge", &crate::widgets::fmt_speed(ui, t0.plunge))]));
                    }
                } else if let Some(t0) = tools.iter().find(|t| t.id == p.tool) {
                    // what the machine will really run (its limits applied, after this operation's own values), with a warning when that differs
                    let asked = match &p.custom { Some(cf) if opkind::shows(k, Setting::Custom, p) => cf.apply(t0), _ => t0.clone() };
                    let (t, warn) = match &machine_now { Some(m) => (m.hold(&asked), m.hold_text(&asked)), None => (asked.clone(), String::new()) };
                    let ang = if putiacnc_core::toollib::has_angle(&t.shape) { format!(" {}°", t.angle) } else { String::new() };
                    ui.weak(tr_f("{shape}{angle} · Ø{dia} · {flutes} · {rpm} rpm · feed {feed} · plunge {plunge} · step {step}% · {pass}/pass",
                        &[("shape", &putiacnc_core::toollib::shape_label(&t.shape)), ("angle", &ang), ("dia", &putiacnc_core::toollib::fmt_dia(t.dia, &t.sys, true)), ("flutes", &tr_n(t.flutes as u64, "{n} flute", "{n} flutes")), ("rpm", &t.rpm), ("feed", &crate::widgets::fmt_speed(ui, t.feed)), ("plunge", &crate::widgets::fmt_speed(ui, t.plunge)), ("step", &t.so), ("pass", &crate::widgets::fmt_len(ui, t.pd))]));
                    // the flat end mill that clears the floor of a V-carve has its own values
                    if let Some(f0) = p.flat_mill().and_then(|id| tools.iter().find(|t| t.id == id)) {
                        let asked = match &p.custom2 { Some(cf) => cf.apply(f0), None => f0.clone() };
                        let f = match &machine_now { Some(m) => m.hold(&asked), None => asked };
                        ui.weak(tr_f("Floor: {shape} · Ø{dia} · {flutes} · {rpm} rpm · feed {feed} · plunge {plunge} · step {step}% · {pass}/pass",
                            &[("shape", &putiacnc_core::toollib::shape_label(&f.shape)), ("dia", &putiacnc_core::toollib::fmt_dia(f.dia, &f.sys, true)), ("flutes", &tr_n(f.flutes as u64, "{n} flute", "{n} flutes")), ("rpm", &f.rpm), ("feed", &crate::widgets::fmt_speed(ui, f.feed)), ("plunge", &crate::widgets::fmt_speed(ui, f.plunge)), ("step", &f.so), ("pass", &crate::widgets::fmt_len(ui, p.vcarve_clear_pass(&f)))]));
                    }
                    if !warn.is_empty() {
                        let col = crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode);
                        crate::checkui::warn_line(ui, col, &tr_f("Held to the machine's limits: {warn}.", &[("warn", &warn)]))
                            .tip(tr("The G-code uses the limited values. Change the limits in File → Machines, or the tool's values in the tool library."));
                    }
                }
                // the generator's notes on this operation come last: they arrive with the toolpath, and nothing above moves then
                for (_, note) in op_notes.iter().filter(|(index, _)| *index == i) {
                    ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap(true));
                }
            });
            // the border is painted on the header's own width, so the two always match; the operation that owns the
            // selected shapes gets a stronger one in the text colour in its place
            {
                let card = egui::Rect::from_min_max(card_hdr.0.min, egui::pos2(card_hdr.0.max.x, body_card.response.rect.max.y));
                // the colour border only below the header (above it the header is the border); its corners are concentric
                // with the header's, so nothing pokes out at the top
                let below = ui.painter().with_clip_rect(egui::Rect::from_min_max(egui::pos2(card.min.x - 2.0, card_hdr.0.max.y), card.max + egui::vec2(2.0, 2.0)));
                below.rect_stroke(card.shrink(0.75), egui::Rounding { nw: 0.0, ne: 0.0, sw: 5.25, se: 5.25 }, egui::Stroke::new(1.5_f32, card_col));
                if card_hdr.1 { ui.painter().rect_stroke(card.shrink(1.0), 5.0, egui::Stroke::new(2.0_f32, ui.visuals().text_color())); }
            }
            drag_rows.push((id,egui::Rect::from_min_max(card_hdr.0.min,egui::pos2(card_hdr.0.right(),ui.cursor().top()))));
            if let Some(t) = trap { crate::csd::card_end(ui, t); }
            ui.spacing_mut().item_spacing.y = sy;
        }
            ui.add_space(6.0);
        }
        if let Some((id,slot))=crate::opdrag::finish(ui,&drag_rows){
            if shapes::reorder_operation(d,id,slot){changed=true;ui.data_mut(|x|x.insert_temp(egui::Id::new("op_scroll_target"),id));ui.ctx().request_repaint();}
        }
        if let Some((i, dir)) = act_move {
            let j = i as i32 + dir;
            if j >= 0 && (j as usize) < d.ops.len() { let id = d.ops[i].id; d.ops.swap(i, j as usize); ui.data_mut(|x| x.insert_temp(egui::Id::new("op_scroll_target"), id)); ui.ctx().request_repaint(); changed = true; }
        }
        eye_out = act_eye;
        if let Some((id, action)) = act_use { changed |= shapes::edit_operation_shapes(d, sel, id, action); }
        if let Some((id, seed)) = part_tabs_act {
            changed |= putiacnc_core::parts::clear_part_tabs(d, id);
            if let Some(n) = seed { changed |= putiacnc_core::parts::seed_part_tabs(d, id, n); }
        }
        if let Some((id, a)) = preset_act {
            let name = d.ops.iter().find(|o| o.id == id).and_then(|o| o.p.preset.clone());
            match a {
                crate::presetui::Act::Reapply => { if let Some(pr) = presets.iter().find(|p| Some(&p.name) == name.as_ref()) { changed |= pr.reapply(d, id); } }
                crate::presetui::Act::Unlink => { if let Some(o) = d.ops.iter_mut().find(|o| o.id == id) { o.p.preset = None; changed = true; } }
                crate::presetui::Act::Update => { preset_update = d.ops.iter().find(|o| o.id == id).cloned(); }
            }
        }
        if let Some(i) = act_remove {
            let id = d.ops[i].id;
            if *solo_op==Some(id) {*solo_op=None;}
            shapes::remove_operation(d,id);
            changed = true;
        }
        if d.ops.is_empty() && crate::widgets::card_notes(ui) { ui.weak(tr("Select the shapes, then add an operation for them.")); }


        }
        if !ops {
        obj_action = crate::objlist::section(ui, d, sel, edit_ver, &mut changed);
        if !in_ops { imports_section(ui, d, sel, &mut group_act, &mut changed); }
        }
        });
        panel_changed = c;
    });
    if edit_in_design {
        // the stock card unfolds, so the click lands on what it named
        let mut c = crate::widgets::sidebar_collapsed(ui.ctx());
        c.retain(|k| k != "stock" && k != "machine");
        crate::widgets::set_sidebar_collapsed(ui.ctx(), c);
        let ctx = ui.ctx().clone();
        app.run_action(&ctx, crate::app::actions::ActionId::StepDesign);
    }
    let _ = changed;
    if panel_changed.any() { app.after_edit(&panel_changed); }
    if sel_copy != *app.doc.selection() { app.doc.set_selection(sel_copy); }
    if let Some((id, only)) = eye_out {
        if only {
            let others: Vec<i64> = app.doc.data().ops.iter().map(|o| o.id).filter(|&x| x != id).collect();
            // Alt on the only visible operation brings everything back
            let all_hidden = others.iter().all(|x| app.doc.data().hidden_ops.contains(x));
            app.doc.set_hidden_ops(if all_hidden { vec![] } else { others });
        } else { app.doc.toggle_hidden_op(id); }
    }
    // a saved preset replaces one of the same name, and the operation it was saved from is linked to it
    if let Some((id,p))=saved_preset{
        let name=p.name.clone();
        match app.ui.prefs.operation_presets.iter_mut().find(|x|x.name==name){Some(x)=>*x=p,None=>app.ui.prefs.operation_presets.push(p)}
        app.edit(None,|d|if let Some(o)=d.ops.iter_mut().find(|o|o.id==id){o.p.preset=Some(name);});
    }
    if let Some(op)=preset_update{putiacnc_core::op_presets::update_from(&mut app.ui.prefs.operation_presets,&op,app.doc.data());}
    if let Some((pocket, plug, pc)) = piece_act {
        app.edit(None, |d| putiacnc_core::shapes::put_plug_on_piece(d, pocket, plug, pc));
        app.doc.sel_mut().clear();
    }
    if let Some(act) = obj_action {
        match act {
            crate::objlist::PanelAction::Group => app.group_selection(),
            crate::objlist::PanelAction::Ungroup => app.ungroup_selection(),
            crate::objlist::PanelAction::Move(ids, target) => app.edit_layer(crate::layers::LayerEdit::Move(ids, target)),
            crate::objlist::PanelAction::DeleteLayer(id) => app.edit_layer(crate::layers::LayerEdit::Delete(id)),
        }
    }
    if let Some((g, act)) = group_act {
        match (g, act) {
            (Some(-1), GroupAct::SetScale) => { app.canvas.measure.clear(); app.canvas.bd_scale = Some(0.0); app.choose_tool(crate::app::Mode::Measure); }
            (Some(-1), GroupAct::Delete) => { app.edit(Some(tr("Delete backdrop")), |d| d.backdrop = None); app.canvas.backdrop_tex = None; }
            (Some(id), GroupAct::Delete) => {
                app.doc.set_selection(app.doc.data().loops.iter().filter(|l| l.grp == Some(id)).map(|l| l.id).collect());
                app.delete_selection();
                if app.doc.data().groups.iter().any(|x| x.id == id) { app.edit(None, |d| d.groups.retain(|x| x.id != id)); }
            }
            (Some(id), GroupAct::EditText) => app.edit_text(id),
            (Some(id), GroupAct::ToOutlines) => app.text_to_outlines(id),
            (Some(_), GroupAct::SetScale) => {}
            (None, GroupAct::Delete) => { app.edit(Some(tr("Delete 3D model")), |d| d.relief = None); }
            (None, _) => {}
        }
    }
    if open_tools { app.ui.win.tools = true; }
    if open_machines { app.ui.win.machines = true; }
    if let Some(id) = mach_pick { app.set_machine(&id); }
}

/// A bold name (of an imported file) on one line that stops short of the delete button at the right, cut with an ellipsis when it is
/// too long (the whole name is the tooltip), so a long file name never makes the panel wider than it is.
/// A bold name that is cut short to leave `reserve` px at the right for icon buttons.
fn long_name_r(ui: &mut Ui, text: &str, reserve: f32) {
    let w = (ui.available_width() - reserve).max(40.0);
    ui.allocate_ui_with_layout(egui::vec2(w, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(w);
        ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate(true)).on_hover_text(text);
    });
}
