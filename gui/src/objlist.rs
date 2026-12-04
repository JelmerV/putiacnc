//! The unified Objects panel of the left sidebar: layers as expandable containers holding every shape,
//! placed text, and user group.
//!
//! - Layer headers show a subtle active-drawing-layer indicator (left accent bar + small pen icon) that
//!   is visually distinct from object selection (blue row fill).
//! - Double-click renames both layers and objects; right-click opens context menus; dragging an object
//!   (or multi-selection) onto any layer header or child row moves it in one undo step.
//! - Search auto-expands matching layers across the drawing and restores the previous collapse state
//!   when cleared.
//! - Large drawings stay fast via memoized flattened `objects::Tree` + `ScrollArea::show_rows`.
use crate::icons::{paint_icon, row_kind_icon, row_toggle_button, small_icon_button, Icon};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use putiacnc_core::i18n::{tr, tr_f, tr_n};
use putiacnc_core::model::ProjectData;
use putiacnc_core::objects::{self, LayerRef, Row, RowKind, Tree, TreeItem, MIXED_LAYER_ID, PARTS_SECTION_ID};
use putiacnc_core::selection;
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

const ROW_H: f32 = 25.0;

fn query_id() -> egui::Id { egui::Id::new("objects_query") }
fn collapsed_id() -> egui::Id { egui::Id::new("objects_collapsed_layers") }
fn rename_id() -> egui::Id { egui::Id::new("objects_rename_target") }
fn memo_id() -> egui::Id { egui::Id::new("objects_tree_memo") }
fn anchor_id() -> egui::Id { egui::Id::new("objects_sel_anchor") }
fn drag_id() -> egui::Id { egui::Id::new("objects_layer_drag") }

/// Actions requested from the Objects panel that require App-level handling (e.g. cross-layer group prompt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelAction {
    Group,
    Ungroup,
}

#[derive(Clone)]
struct CollapsedState {
    ver: u64,
    set: HashSet<i64>,
}

#[derive(Clone)]
struct ObjTreeMemo {
    edit_ver: u64,
    query: String,
    collapsed_ver: u64,
    tree: Tree,
    op_names: std::collections::HashMap<i64, String>,
    layer_names: std::collections::HashMap<i64, String>,
}

#[derive(Clone)]
enum RenameTarget {
    Layer(i64, String),
    Part(u64, String),
    Object(u64, Option<String>),
}

#[derive(Clone)]
struct DragPayload {
    shapes: Vec<u64>,
    label: String,
    source_layer: Option<i64>,
}

/// Sets the search query programmatically (used by screenshot scenes and tests).
pub fn set_query(ctx: &egui::Context, query: String) {
    ctx.data_mut(|d| {
        if query.is_empty() { d.remove::<String>(query_id()); } else { d.insert_temp(query_id(), query); }
        d.remove::<Arc<ObjTreeMemo>>(memo_id());
    });
}

/// Asks the Objects section to start renaming the row of this shape (`Rename…` in the selection menu).
pub fn start_rename(ctx: &egui::Context, shape: u64) {
    ctx.data_mut(|d| {
        d.insert_temp(rename_id(), RenameTarget::Object(shape, None));
        // Clear any collapsed layers only if needed; the section also ensures the target's layer is visible.
        d.remove::<Arc<ObjTreeMemo>>(memo_id());
    });
    let mut folded = crate::widgets::sidebar_collapsed(ctx);
    folded.retain(|s| s != "objects");
    crate::widgets::set_sidebar_collapsed(ctx, folded);
}

fn build_memo(d: &ProjectData, edit_ver: u64, query: &str, collapsed: &CollapsedState) -> Arc<ObjTreeMemo> {
    let tree = objects::tree(d, query, &collapsed.set);
    let op_names = d.ops.iter().map(|o| (o.id, objects::operation_name(o))).collect();
    let layer_names = d.all_layers().into_iter().map(|l| (l.id, l.name)).collect();
    Arc::new(ObjTreeMemo {
        edit_ver,
        query: query.to_string(),
        collapsed_ver: collapsed.ver,
        tree,
        op_names,
        layer_names,
    })
}

/// The unified Objects (and Parts) section: layers as expandable containers + objects + linked Parts.
/// Edits to layers/objects mutate `d` and set `*changed = true`; clicks update `sel`.
pub fn section(
    ui: &mut Ui,
    d: &mut ProjectData,
    sel: &mut BTreeSet<u64>,
    edit_ver: u64,
    changed: &mut bool,
) -> Option<PanelAction> {
    ui.separator();
    let mut query: String = ui.data(|x| x.get_temp(query_id())).unwrap_or_default();
    let mut collapsed: CollapsedState = ui.data(|x| x.get_temp(collapsed_id())).unwrap_or(CollapsedState { ver: 0, set: HashSet::new() });
    let mut rename: Option<RenameTarget> = ui.data(|x| x.get_temp(rename_id()));

    // If an external Rename command targeted a shape or instance inside a collapsed section, expand it so the field is visible.
    if let Some(RenameTarget::Object(shape_id, None)) = &rename {
        let expand_id = if let Some(l) = d.loops.iter().find(|x| x.id == *shape_id) {
            Some(d.layer_of(l))
        } else if d.instances.iter().any(|i| i.id == *shape_id) {
            Some(PARTS_SECTION_ID)
        } else {
            None
        };
        if let Some(id) = expand_id {
            if collapsed.set.remove(&id) {
                collapsed.ver = collapsed.ver.wrapping_add(1);
                ui.data_mut(|x| x.insert_temp(collapsed_id(), collapsed.clone()));
            }
        }
    }

    let cached: Option<Arc<ObjTreeMemo>> = ui.data(|x| x.get_temp(memo_id()));
    let mut memo = match cached {
        Some(m) if m.edit_ver == edit_ver && m.query == query && m.collapsed_ver == collapsed.ver => m,
        _ => {
            let next = build_memo(d, edit_ver, &query, &collapsed);
            ui.data_mut(|x| x.insert_temp(memo_id(), Arc::clone(&next)));
            next
        }
    };

    let mut local_changed = false;
    let mut collapsed_changed = false;
    let mut action: Option<PanelAction> = None;

    // --- Section header: Objects (N) / Objects & Parts (N) + Add layer button -------------------
    let mut open = true;
    ui.horizontal(|ui| {
        let title = if d.parts.is_empty() {
            tr_f("Objects ({n})", &[("n", &memo.tree.rows.len())])
        } else {
            tr_f("Objects & Parts ({n})", &[("n", &memo.tree.rows.len())])
        };
        open = crate::widgets::sidebar_header(ui, "objects", &title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if small_icon_button(ui, Icon::Add, true, tr("Add a layer; new shapes go on the active layer")).clicked() {
                let n = d.layers.len().max(1) + 1;
                let id = d.add_layer(&tr_f("Layer {n}", &[("n", &n)]));
                d.active_layer = id;
                local_changed = true;
            }
        });
    });
    if !open {
        if local_changed {
            *changed = true;
            ui.data_mut(|x| x.remove::<Arc<ObjTreeMemo>>(memo_id()));
        }
        return None;
    }

    // --- Search bar (auto-expands matching layers; clearing restores previous collapse state) ----
    if !d.loops.is_empty() || !d.instances.is_empty() || d.layers.len() > 1 {
        let mut clear_search = false;
        let search_resp = ui.horizontal(|ui| {
            let clear_w = if query.is_empty() { 0.0 } else { 26.0 };
            let w = (ui.available_width() - clear_w).max(60.0);
            let r = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text(tr("Find by name, kind, operation or layer"))
                    .desired_width(w),
            );
            if !query.is_empty() && row_toggle_button(ui, Icon::Close, false, false, tr("Clear search")).clicked() {
                clear_search = true;
            }
            r
        }).inner;
        if clear_search {
            query.clear();
            ui.data_mut(|x| x.remove::<String>(query_id()));
            memo = build_memo(d, edit_ver, &query, &collapsed);
            ui.data_mut(|x| x.insert_temp(memo_id(), Arc::clone(&memo)));
        } else if search_resp.changed() {
            ui.data_mut(|x| x.insert_temp(query_id(), query.clone()));
            memo = build_memo(d, edit_ver, &query, &collapsed);
            ui.data_mut(|x| x.insert_temp(memo_id(), Arc::clone(&memo)));
        }
        // Enter in the search box selects every visible match
        if search_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !query.trim().is_empty() {
            *sel = memo.tree.matched_rows.iter()
                .map(|&idx| &memo.tree.rows[idx])
                .filter(|r| !r.hidden && !r.layer_hidden)
                .flat_map(|r| r.shapes.iter().copied())
                .collect();
        }
    }

    let searching = !query.trim().is_empty();
    if searching && memo.tree.items.is_empty() {
        ui.add_space(2.0);
        ui.weak(tr("No object matches the search."));
        if local_changed {
            *changed = true;
            ui.data_mut(|x| x.remove::<Arc<ObjTreeMemo>>(memo_id()));
        }
        return None;
    }

    // --- Drag state -----------------------------------------------------------------------------
    let mut drag: Option<DragPayload> = ui.data(|x| x.get_temp(drag_id()));
    if drag.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        drag = None;
        ui.data_mut(|x| x.remove::<DragPayload>(drag_id()));
    }
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let mut drop_target_layer: Option<i64> = None;

    // --- Deferred actions collected during the row loop -----------------------------------------
    let mut hovered_shapes: Vec<u64> = Vec::new();
    let mut delete_layer_id: Option<i64> = None;
    let mut select_layer_id: Option<i64> = None;
    let mut move_request: Option<(Vec<u64>, i64)> = None;
    let mut anchor: Option<usize> = ui.data(|x| x.get_temp(anchor_id()));
    let all_layers_snapshot = d.all_layers();
    let multi_layers = all_layers_snapshot.len() > 1;
    let has_mixed = memo.tree.items.iter().any(|i| matches!(i, TreeItem::MixedHeader { .. }));

    // --- Virtualized tree scroll area -----------------------------------------------------------
    let max_h = (ROW_H * 14.0).min(400.0);
    let scroll_out = egui::ScrollArea::vertical()
        .id_source("objects_scroll")
        .max_height(max_h)
        .auto_shrink([false, true])
        .show_rows(ui, ROW_H, memo.tree.items.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // Edge auto-scroll while dragging an object across a tall tree
            if drag.is_some() {
                if let Some(p) = pointer_pos {
                    let clip = ui.clip_rect();
                    if p.x >= clip.left() - 10.0 && p.x <= clip.right() + 10.0 {
                        let speed = if p.y < clip.top() + 28.0 { 6.0 } else if p.y > clip.bottom() - 28.0 { -6.0 } else { 0.0 };
                        if speed != 0.0 {
                            ui.scroll_with_delta(Vec2::new(0.0, speed));
                            ui.ctx().request_repaint();
                        }
                    }
                }
            }

            for item_idx in range {
                match &memo.tree.items[item_idx] {
                    TreeItem::Layer { layer, total_count, shown_count, layer_ops, expanded, active } => {
                        let layer_id = layer.id;
                        let total_count = *total_count;
                        let shown_count = *shown_count;
                        let expanded = *expanded;
                        let active = *active;
                        let layer_ops_str: String = layer_ops.iter()
                            .filter_map(|id| memo.op_names.get(id).map(String::as_str))
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.push_id(("obj_layer", layer_id), |ui| {
                            let row_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), ROW_H));
                            let drag_over = drag.is_some() && pointer_pos.is_some_and(|p| row_rect.contains(p));
                            if drag_over { drop_target_layer = Some(layer_id); }

                            // Subtle neutral header background (distinct from blue object selection!)
                            let bg = if drag_over {
                                ui.visuals().selection.bg_fill.gamma_multiply(0.18)
                            } else if multi_layers || has_mixed || !d.parts.is_empty() {
                                ui.visuals().faint_bg_color
                            } else {
                                Color32::TRANSPARENT
                            };
                            if bg != Color32::TRANSPARENT {
                                ui.painter().rect_filled(row_rect.shrink2(Vec2::new(0.0, 1.0)), 4.0, bg);
                            }
                            if drag_over {
                                ui.painter().rect_stroke(row_rect.shrink(1.0), 4.0, Stroke::new(1.5_f32, ui.visuals().selection.bg_fill));
                            }
                            // Distinct active drawing layer indicator: crisp left accent bar (not blue row fill)
                            if active {
                                let bar = Rect::from_min_size(
                                    Pos2::new(row_rect.min.x + 1.0, row_rect.min.y + 4.0),
                                    Vec2::new(3.0, ROW_H - 8.0),
                                );
                                ui.painter().rect_filled(bar, 1.5, ui.visuals().selection.bg_fill);
                            }

                            let row_hovered = pointer_pos.is_some_and(|p| row_rect.contains(p));

                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ROW_H),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    ui.add_space(5.0);

                                    // Expand / collapse chevron
                                    let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::new(16.0, ROW_H), Sense::click());
                                    let chev_col = if total_count == 0 {
                                        ui.visuals().weak_text_color().gamma_multiply(0.45)
                                    } else if chev_resp.hovered() {
                                        ui.visuals().text_color()
                                    } else {
                                        ui.visuals().weak_text_color()
                                    };
                                    paint_icon(ui.painter(), if expanded { Icon::ChevD } else { Icon::ChevR }, chev_rect.center(), chev_col, 0.42);
                                    if chev_resp.on_hover_text(if expanded { tr("Collapse layer") } else { tr("Expand layer") }).clicked() && !searching {
                                        if expanded { collapsed.set.insert(layer_id); } else { collapsed.set.remove(&layer_id); }
                                        collapsed_changed = true;
                                    }

                                    // Compact layer colour dot
                                    let mut rgb = layer.rgb().unwrap_or([0x80, 0x80, 0x80]);
                                    if crate::colorpick::swatch(ui, layer_id, &mut rgb, tr("The colour of this layer's shapes while they are not in an operation")).changed() {
                                        if let Some(x) = d.layer_mut(layer_id) {
                                            x.color = putiacnc_core::model::hex_rgb(rgb);
                                            local_changed = true;
                                        }
                                    }

                                    // Right-aligned controls: Lock, Eye, subtle count, active pen indicator
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        ui.add_space(4.0);
                                        if row_toggle_button(
                                            ui,
                                            Icon::Lock,
                                            layer.locked,
                                            false,
                                            if layer.locked { tr("Unlock this layer") } else { tr("Lock this layer: its shapes cannot be moved or changed") },
                                        ).clicked() {
                                            if let Some(x) = d.layer_mut(layer_id) {
                                                x.locked = !layer.locked;
                                                local_changed = true;
                                            }
                                        }
                                        if row_toggle_button(
                                            ui,
                                            if layer.hidden { Icon::EyeOff } else { Icon::Eye },
                                            layer.hidden,
                                            false,
                                            if layer.hidden { tr("Show this layer") } else { tr(crate::layers::HIDDEN_TIP) },
                                        ).clicked() {
                                            if let Some(x) = d.layer_mut(layer_id) {
                                                x.hidden = !layer.hidden;
                                                local_changed = true;
                                            }
                                            // Deselect hidden shapes so they cannot be moved unseen
                                            if !layer.hidden {
                                                for l in &d.loops {
                                                    if d.layer_of(l) == layer_id { sel.remove(&l.id); }
                                                }
                                            }
                                        }

                                        // Subtle muted count (no ambiguous button framing)
                                        let count_str = if searching && shown_count != total_count {
                                            format!("{shown_count}/{total_count}")
                                        } else {
                                            total_count.to_string()
                                        };
                                        ui.add_space(3.0);
                                        ui.label(egui::RichText::new(count_str).weak().small());

                                        // Subtle active drawing layer pen indicator (always visible when active, faint on hover when inactive)
                                        if active || (row_hovered && multi_layers) {
                                            ui.add_space(2.0);
                                            let (pen_rect, pen_resp) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                                            let pen_col = if active {
                                                ui.visuals().selection.bg_fill
                                            } else if pen_resp.hovered() {
                                                ui.visuals().text_color()
                                            } else {
                                                ui.visuals().weak_text_color().gamma_multiply(0.55)
                                            };
                                            paint_icon(ui.painter(), Icon::Pen, pen_rect.center(), pen_col, 0.44);
                                            let pen_tip = if active {
                                                tr("Active drawing layer: new shapes go on this layer")
                                            } else {
                                                tr("Click to draw new shapes on this layer")
                                            };
                                            if pen_resp.on_hover_text(pen_tip).clicked() && !active {
                                                d.active_layer = layer_id;
                                                local_changed = true;
                                            }
                                        }

                                        // Layer name (remaining width): click sets active drawing layer, double-click renames, right-click opens menu
                                        let w = ui.available_width().max(40.0);
                                        match &mut rename {
                                            Some(RenameTarget::Layer(id, buf)) if *id == layer_id => {
                                                let r = ui.add(egui::TextEdit::singleline(buf).desired_width(w));
                                                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                                                let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                                let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
                                                if cancel {
                                                    rename = None;
                                                } else if r.lost_focus() || away {
                                                    let trimmed = buf.trim();
                                                    if !trimmed.is_empty() {
                                                        if let Some(x) = d.layer_mut(layer_id) {
                                                            if x.name != trimmed { x.name = trimmed.to_string(); local_changed = true; }
                                                        }
                                                    }
                                                    rename = None;
                                                }
                                            }
                                            _ => {
                                                let r = ui.allocate_response(Vec2::new(w, ROW_H), Sense::click());
                                                let col = if layer.hidden { ui.visuals().weak_text_color() } else { ui.visuals().strong_text_color() };
                                                let font = egui::TextStyle::Body.resolve(ui.style());
                                                let mut job = egui::text::LayoutJob::default();
                                                job.append(&layer.name, 0.0, egui::TextFormat { font_id: font.clone(), color: col, ..Default::default() });
                                                if !layer_ops_str.is_empty() {
                                                    let cut_by = tr_f("Cut by {ops}", &[("ops", &layer_ops_str)]);
                                                    job.append(&format!("  {cut_by}"), 0.0, egui::TextFormat {
                                                        font_id: egui::FontId::new(font.size * 0.85, font.family.clone()),
                                                        color: ui.visuals().weak_text_color(),
                                                        ..Default::default()
                                                    });
                                                }
                                                job.wrap = egui::text::TextWrapping { max_width: (w - 6.0).max(20.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
                                                let galley = ui.painter().layout_job(job);
                                                ui.painter().with_clip_rect(r.rect).galley(
                                                    Pos2::new(r.rect.left() + 3.0, r.rect.center().y - galley.size().y / 2.0),
                                                    galley,
                                                    col,
                                                );
                                                if r.clicked() && d.active_layer != layer_id {
                                                    d.active_layer = layer_id;
                                                    local_changed = true;
                                                }
                                                if r.double_clicked() {
                                                    rename = Some(RenameTarget::Layer(layer_id, layer.name.clone()));
                                                }
                                                let base_tip = if active {
                                                    tr("Active drawing layer: new shapes go here. Double-click to rename, right-click for actions.")
                                                } else {
                                                    tr("Click to put new shapes on this layer. Double-click to rename, right-click for actions.")
                                                };
                                                let tip = if layer_ops_str.is_empty() {
                                                    base_tip.to_string()
                                                } else {
                                                    let cut_by = tr_f("Cut by {ops}", &[("ops", &layer_ops_str)]);
                                                    let explain = tr("These operations cut every shape on this layer, also the ones drawn on it later");
                                                    format!("{base_tip}\n{cut_by}\n{explain}")
                                                };
                                                let r = r.on_hover_text(tip);
                                                r.context_menu(|ui| {
                                                    if ui.add_enabled(!active, egui::Button::new(tr("Set as active drawing layer")))
                                                        .on_disabled_hover_text(tr("New shapes already go on this layer"))
                                                        .clicked()
                                                    {
                                                        d.active_layer = layer_id;
                                                        local_changed = true;
                                                        ui.close_menu();
                                                    }
                                                    let can_select = total_count > 0 && !layer.hidden;
                                                    let select_why = if layer.hidden { tr("Show this layer to select its objects") } else { tr("No objects on this layer") };
                                                    if ui.add_enabled(can_select, egui::Button::new(tr("Select all objects on layer")))
                                                        .on_disabled_hover_text(select_why)
                                                        .clicked()
                                                    {
                                                        select_layer_id = Some(layer_id);
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(tr("Rename")).clicked() {
                                                        rename = Some(RenameTarget::Layer(layer_id, layer.name.clone()));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(if layer.hidden { tr("Show layer") } else { tr("Hide layer") }).clicked() {
                                                        if let Some(x) = d.layer_mut(layer_id) { x.hidden = !layer.hidden; local_changed = true; }
                                                        if !layer.hidden {
                                                            for l in &d.loops { if d.layer_of(l) == layer_id { sel.remove(&l.id); } }
                                                        }
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(if layer.locked { tr("Unlock layer") } else { tr("Lock layer") }).clicked() {
                                                        if let Some(x) = d.layer_mut(layer_id) { x.locked = !layer.locked; local_changed = true; }
                                                        ui.close_menu();
                                                    }
                                                    ui.separator();
                                                    if ui.add_enabled(layer_id != 0, egui::Button::new(tr("Delete layer")))
                                                        .on_disabled_hover_text(tr("The first layer cannot be deleted: every drawing has one"))
                                                        .clicked()
                                                    {
                                                        delete_layer_id = Some(layer_id);
                                                        ui.close_menu();
                                                    }
                                                });
                                            }
                                        }
                                    });
                                },
                            );
                        });
                    }

                    TreeItem::MixedHeader { count, expanded } => {
                        let count = *count;
                        let expanded = *expanded;
                        ui.push_id("obj_mixed_header", |ui| {
                            let row_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), ROW_H));
                            let warn = crate::msg::colour(crate::app::Level::Warning, ui.visuals().dark_mode);
                            ui.painter().rect_filled(row_rect.shrink2(Vec2::new(0.0, 1.0)), 4.0, warn.gamma_multiply(0.12));
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ROW_H),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.add_space(5.0);
                                    let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::new(16.0, ROW_H), Sense::click());
                                    paint_icon(ui.painter(), if expanded { Icon::ChevD } else { Icon::ChevR }, chev_rect.center(), warn, 0.42);
                                    if chev_resp.clicked() && !searching {
                                        if expanded { collapsed.set.insert(MIXED_LAYER_ID); } else { collapsed.set.remove(&MIXED_LAYER_ID); }
                                        collapsed_changed = true;
                                    }
                                    let label = ui.add(egui::Label::new(egui::RichText::new(tr("Mixed layers")).color(warn).strong()).sense(Sense::click()))
                                        .on_hover_text(tr("These groups contain shapes from more than one layer. Drag them onto a layer or right-click to move them onto one layer."));
                                    label.context_menu(|ui| {
                                        ui.menu_button(tr("Move all to layer"), |ui| {
                                            for l in &all_layers_snapshot {
                                                if ui.button(&l.name).clicked() {
                                                    let shapes: Vec<u64> = memo.tree.rows.iter()
                                                        .filter(|r| matches!(r.layer, LayerRef::Mixed(_)))
                                                        .flat_map(|r| r.shapes.iter().copied())
                                                        .collect();
                                                    move_request = Some((shapes, l.id));
                                                    ui.close_menu();
                                                }
                                            }
                                        });
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        // Reserve eye + lock column width so the count aligns vertically with layer counts
                                        ui.add_space(55.0);
                                        ui.label(egui::RichText::new(count.to_string()).color(warn).small());
                                    });
                                },
                            );
                        });
                    }

                    TreeItem::PartsHeader { count, expanded } => {
                        let count = *count;
                        let expanded = *expanded;
                        ui.push_id("obj_parts_header", |ui| {
                            let row_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), ROW_H));
                            ui.painter().rect_filled(row_rect.shrink2(Vec2::new(0.0, 1.0)), 4.0, ui.visuals().faint_bg_color);
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ROW_H),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.add_space(5.0);
                                    let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::new(16.0, ROW_H), Sense::click());
                                    let chev_col = if chev_resp.hovered() { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                                    paint_icon(ui.painter(), if expanded { Icon::ChevD } else { Icon::ChevR }, chev_rect.center(), chev_col, 0.42);
                                    if chev_resp.on_hover_text(if expanded { tr("Collapse Parts") } else { tr("Expand Parts") }).clicked() && !searching {
                                        if expanded { collapsed.set.insert(PARTS_SECTION_ID); } else { collapsed.set.remove(&PARTS_SECTION_ID); }
                                        collapsed_changed = true;
                                    }
                                    ui.label(egui::RichText::new(tr("Parts")).strong())
                                        .on_hover_text(tr("Linked Parts and their placed instances. Editing a Part updates all its instances."));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.add_space(55.0);
                                        ui.label(egui::RichText::new(count.to_string()).weak().small());
                                    });
                                },
                            );
                        });
                    }

                    TreeItem::Object { row_index } => {
                        let row = &memo.tree.rows[*row_index];
                        let Some(&first) = row.shapes.first() else { continue; };
                        let is_part_row = row.part.is_some() || row.instance;
                        let selected = row.shapes.iter().all(|i| sel.contains(i));
                        ui.push_id(("obj_row", row.part, first), |ui| {
                            let row_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), ROW_H));
                            let row_hovered = pointer_pos.is_some_and(|p| row_rect.contains(p));
                            if row_hovered {
                                hovered_shapes = row.shapes.clone();
                                // Dragging over a child row targets its parent layer so large layers are easy drop targets
                                if drag.is_some() && !is_part_row {
                                    if let Some(lay) = row.layer.single() {
                                        drop_target_layer = Some(lay);
                                    }
                                }
                            }

                            let fill = if selected {
                                ui.visuals().selection.bg_fill.gamma_multiply(0.45)
                            } else if row_hovered {
                                ui.visuals().widgets.hovered.weak_bg_fill
                            } else {
                                Color32::TRANSPARENT
                            };
                            if fill != Color32::TRANSPARENT {
                                ui.painter().rect_filled(row_rect.shrink2(Vec2::new(0.0, 1.0)), 4.0, fill);
                            }

                            // Subtle vertical tree guide lines tying child rows to their header (and instances to their Part)
                            let guide_col = ui.visuals().widgets.noninteractive.bg_stroke.color.gamma_multiply(0.45);
                            let gx = row_rect.left() + 12.0;
                            ui.painter().line_segment([Pos2::new(gx, row_rect.top()), Pos2::new(gx, row_rect.bottom())], Stroke::new(1.0_f32, guide_col));
                            if row.depth > 0 {
                                let gx2 = row_rect.left() + 26.0;
                                ui.painter().line_segment([Pos2::new(gx2, row_rect.top()), Pos2::new(gx2, row_rect.bottom())], Stroke::new(1.0_f32, guide_col));
                            }

                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), ROW_H),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    ui.add_space(18.0 + row.depth as f32 * 14.0);

                                    // Geometry / unit icon
                                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(16.0, ROW_H), Sense::hover());
                                    let dimmed = row.hidden || row.layer_hidden || row.skipped;
                                    let icon_col = if dimmed {
                                        ui.visuals().weak_text_color().gamma_multiply(0.55)
                                    } else if selected {
                                        ui.visuals().text_color().gamma_multiply(0.85)
                                    } else {
                                        ui.visuals().weak_text_color()
                                    };
                                    paint_icon(ui.painter(), row_kind_icon(row.row_kind), icon_rect.center(), icon_col, 0.44);

                                    // Right-aligned Lock, (Scissors for Parts), and Eye buttons (inherited states clearly muted)
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        ui.add_space(4.0);
                                        let lock_inherited = row.layer_locked && !row.locked;
                                        let lock_tip = if lock_inherited {
                                            tr("Locked by its layer or its imported drawing; unlock it there")
                                        } else if row.locked {
                                            tr("Unlock this object")
                                        } else {
                                            tr("Lock this object: it cannot be moved or changed")
                                        };
                                        if row_toggle_button(ui, Icon::Lock, row.locked, lock_inherited, lock_tip).clicked() && !lock_inherited {
                                            local_changed |= objects::set_locked(d, &row.shapes, !row.locked);
                                        }

                                        if is_part_row {
                                            let skip_tip = if row.skipped {
                                                tr("Cut this instance again")
                                            } else {
                                                tr("Don't cut this instance: it stays in the drawing, greyed, and no operation cuts it")
                                            };
                                            if row_toggle_button(ui, Icon::Scissors, row.skipped, false, skip_tip).clicked() {
                                                local_changed |= putiacnc_core::parts::set_skip(d, &row.shapes.iter().copied().collect(), !row.skipped);
                                            }
                                        }

                                        let hide_inherited = row.layer_hidden && !row.hidden;
                                        let eye_tip = if hide_inherited {
                                            tr("Hidden by its layer; show the layer to see it")
                                        } else if row.hidden {
                                            tr("Show this object")
                                        } else {
                                            tr("Hide this object from the drawing. Operations still cut it.")
                                        };
                                        let eye_icon = if row.hidden || row.layer_hidden { Icon::EyeOff } else { Icon::Eye };
                                        if row_toggle_button(ui, eye_icon, row.hidden, hide_inherited, eye_tip).clicked() && !hide_inherited {
                                            local_changed |= objects::set_hidden(d, &row.shapes, !row.hidden);
                                            if !row.hidden {
                                                for id in &row.shapes { sel.remove(id); }
                                            }
                                        }

                                        // Object label + compact operation/group detail
                                        let w = ui.available_width().max(50.0);
                                        let is_renaming_part = matches!(&rename, Some(RenameTarget::Part(id, _)) if row.part == Some(*id));
                                        let is_renaming_obj = row.part.is_none() && matches!(&rename, Some(RenameTarget::Object(at, _)) if *at == first || row.shapes.contains(at));
                                        if is_renaming_part {
                                            if let Some(RenameTarget::Part(part_id, buf)) = &mut rename {
                                                let part_id = *part_id;
                                                let r = ui.add(egui::TextEdit::singleline(buf).desired_width(w));
                                                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                                                let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                                let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
                                                if cancel {
                                                    rename = None;
                                                } else if r.lost_focus() || away {
                                                    local_changed |= objects::rename_part(d, part_id, buf.trim());
                                                    rename = None;
                                                }
                                            }
                                        } else if is_renaming_obj {
                                            if let Some(RenameTarget::Object(_, buf)) = &mut rename {
                                                let text = buf.get_or_insert_with(|| if row.named { row.label.clone() } else { String::new() });
                                                let r = ui.add(egui::TextEdit::singleline(text).hint_text(row.label.as_str()).desired_width(w));
                                                if !r.has_focus() && !r.lost_focus() { r.request_focus(); }
                                                let cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                                let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.rect.contains(p)));
                                                if cancel {
                                                    rename = None;
                                                } else if r.lost_focus() || away {
                                                    local_changed |= objects::set_name(d, &row.shapes, text.trim());
                                                    rename = None;
                                                }
                                            }
                                        } else {
                                            let r = ui.allocate_response(Vec2::new(w, ROW_H), Sense::click_and_drag());
                                            let ops_text = format_ops(row, &memo.op_names);
                                            let detail = compact_detail(row, &ops_text);
                                            let col = if dimmed {
                                                ui.visuals().weak_text_color()
                                            } else {
                                                ui.visuals().text_color()
                                            };
                                            let detail_col = if selected {
                                                ui.visuals().text_color().gamma_multiply(0.75)
                                            } else {
                                                ui.visuals().weak_text_color()
                                            };
                                            let font = egui::TextStyle::Body.resolve(ui.style());
                                            let mut job = egui::text::LayoutJob::default();
                                            job.append(&row.label, 0.0, egui::TextFormat {
                                                font_id: font.clone(),
                                                color: col,
                                                italics: !row.named && row.row_kind != RowKind::Text && !is_part_row,
                                                ..Default::default()
                                            });
                                            if !detail.is_empty() {
                                                job.append(&format!("  {detail}"), 0.0, egui::TextFormat {
                                                    font_id: egui::FontId::new(font.size * 0.85, font.family.clone()),
                                                    color: detail_col,
                                                    ..Default::default()
                                                });
                                            }
                                            job.wrap = egui::text::TextWrapping {
                                                max_width: (w - 4.0).max(20.0),
                                                max_rows: 1,
                                                break_anywhere: true,
                                                overflow_character: Some('…'),
                                            };
                                            let galley = ui.painter().layout_job(job);
                                            ui.painter().with_clip_rect(r.rect).galley(
                                                Pos2::new(r.rect.left() + 2.0, r.rect.center().y - galley.size().y / 2.0),
                                                galley,
                                                col,
                                            );

                                            // Drag to move object (or multi-selection) between layers (not applicable to Linked Parts)
                                            if !is_part_row && r.drag_started() && (multi_layers || has_mixed) {
                                                let payload = if selected && sel.len() > row.shapes.len() {
                                                    let shapes: Vec<u64> = sel.iter().copied().collect();
                                                    let uc = selection::unit_count(d, sel);
                                                    DragPayload {
                                                        shapes,
                                                        label: tr_n(uc as u64, "{n} object", "{n} objects"),
                                                        source_layer: None,
                                                    }
                                                } else {
                                                    DragPayload {
                                                        shapes: row.shapes.clone(),
                                                        label: row.label.clone(),
                                                        source_layer: row.layer.single(),
                                                    }
                                                };
                                                drag = Some(payload.clone());
                                                ui.data_mut(|x| x.insert_temp(drag_id(), payload));
                                            }

                                            // Click selection: plain, Ctrl/Cmd toggle, Shift range
                                            if r.clicked() {
                                                let (ctrl, shift) = ui.input(|i| {
                                                    let from_ev = i.events.iter().find_map(|e| match e {
                                                        egui::Event::PointerButton { modifiers, .. } => Some(*modifiers),
                                                        _ => None,
                                                    });
                                                    let m = from_ev.unwrap_or(i.modifiers);
                                                    (m.ctrl || m.command, m.shift)
                                                });
                                                let visible: Vec<u64> = if row.hidden || row.layer_hidden { vec![] } else { row.shapes.clone() };
                                                if shift {
                                                    if let Some(from) = anchor {
                                                        let (lo, hi) = if from <= item_idx { (from, item_idx) } else { (item_idx, from) };
                                                        if !ctrl { sel.clear(); }
                                                        for i in lo..=hi {
                                                            if let Some(TreeItem::Object { row_index: ri }) = memo.tree.items.get(i) {
                                                                let target = &memo.tree.rows[*ri];
                                                                if !target.hidden && !target.layer_hidden {
                                                                    sel.extend(target.shapes.iter().copied());
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        sel.extend(visible);
                                                    }
                                                } else if ctrl {
                                                    if selected {
                                                        for id in &row.shapes { sel.remove(id); }
                                                    } else {
                                                        sel.extend(visible);
                                                    }
                                                    anchor = Some(item_idx);
                                                } else {
                                                    *sel = visible.into_iter().collect();
                                                    anchor = Some(item_idx);
                                                }
                                            }
                                            if r.double_clicked() {
                                                rename = Some(match row.part {
                                                    Some(part_id) => RenameTarget::Part(part_id, row.label.clone()),
                                                    None => RenameTarget::Object(first, None),
                                                });
                                            }

                                            // Rich hover tooltip (kind, layer, operations, and tips)
                                            let tooltip = object_tooltip(row, &ops_text, &memo.layer_names);
                                            let r = r.on_hover_text(tooltip);

                                            // Context menu on object / Part row
                                            r.context_menu(|ui| {
                                                if !selected && !row.hidden && !row.layer_hidden {
                                                    *sel = row.shapes.iter().copied().collect();
                                                }
                                                if ui.button(tr("Rename")).clicked() {
                                                    rename = Some(match row.part {
                                                        Some(part_id) => RenameTarget::Part(part_id, row.label.clone()),
                                                        None => RenameTarget::Object(first, None),
                                                    });
                                                    ui.close_menu();
                                                }
                                                if is_part_row {
                                                    if ui.button(if row.skipped { tr("Cut this instance again") } else { tr("Skip cutting") }).clicked() {
                                                        local_changed |= putiacnc_core::parts::set_skip(d, &row.shapes.iter().copied().collect(), !row.skipped);
                                                        ui.close_menu();
                                                    }
                                                } else if multi_layers {
                                                    let current_single = if selected && sel.len() > row.shapes.len() {
                                                        None
                                                    } else {
                                                        row.layer.single()
                                                    };
                                                    let move_shapes: Vec<u64> = if selected && !sel.is_empty() {
                                                        sel.iter().copied().collect()
                                                    } else {
                                                        row.shapes.clone()
                                                    };
                                                    ui.menu_button(tr("Move to layer"), |ui| {
                                                        for l in &all_layers_snapshot {
                                                            let here = current_single == Some(l.id);
                                                            let lbl = if here { format!("✓ {}", l.name) } else { l.name.clone() };
                                                            if ui.add_enabled(!here, egui::Button::new(lbl))
                                                                .on_disabled_hover_text(tr("Already on this layer"))
                                                                .clicked()
                                                            {
                                                                move_request = Some((move_shapes.clone(), l.id));
                                                                ui.close_menu();
                                                            }
                                                        }
                                                    });
                                                }
                                                if ui.add_enabled(!hide_inherited, egui::Button::new(if row.hidden { tr("Show") } else { tr("Hide") }))
                                                    .on_disabled_hover_text(tr("Hidden by its layer; show the layer to see it"))
                                                    .clicked()
                                                {
                                                    local_changed |= objects::set_hidden(d, &row.shapes, !row.hidden);
                                                    if !row.hidden { for id in &row.shapes { sel.remove(id); } }
                                                    ui.close_menu();
                                                }
                                                if ui.add_enabled(!lock_inherited, egui::Button::new(if row.locked { tr("Unlock") } else { tr("Lock") }))
                                                    .on_disabled_hover_text(tr("Locked by its layer or its imported drawing; unlock it there"))
                                                    .clicked()
                                                {
                                                    local_changed |= objects::set_locked(d, &row.shapes, !row.locked);
                                                    ui.close_menu();
                                                }
                                                if !is_part_row {
                                                    let can_grp = selection::can_group(d, sel);
                                                    let in_grp = selection::in_group(d, sel);
                                                    if can_grp || in_grp {
                                                        ui.separator();
                                                        if can_grp && ui.button(tr("Group")).clicked() {
                                                            action = Some(PanelAction::Group);
                                                            ui.close_menu();
                                                        }
                                                        if in_grp && ui.button(tr("Ungroup")).clicked() {
                                                            action = Some(PanelAction::Ungroup);
                                                            ui.close_menu();
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    });
                                },
                            );
                        });
                    }
                }
            }
        });
    let _ = scroll_out;

    // --- Finish drag-and-drop on release (one undo step) ----------------------------------------
    if let Some(payload) = &drag {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(p) = pointer_pos {
            let target_name = drop_target_layer.and_then(|id| memo.layer_names.get(&id).cloned());
            let pill_text = match target_name {
                Some(name) => tr_f("Move {what} → {layer}", &[("what", &payload.label), ("layer", &name)]),
                None => tr_f("Move {what}", &[("what", &payload.label)]),
            };
            egui::Area::new(egui::Id::new("objects_drag_pill"))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(p + Vec2::new(14.0, 12.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style())
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| { ui.label(pill_text); });
                });
        }
        if ui.input(|i| i.pointer.any_released()) {
            if let Some(target) = drop_target_layer {
                if payload.source_layer != Some(target) {
                    local_changed |= objects::move_to_layer(d, &payload.shapes, target);
                }
            }
            ui.data_mut(|x| x.remove::<DragPayload>(drag_id()));
        } else if !ui.input(|i| i.pointer.any_down()) {
            ui.data_mut(|x| x.remove::<DragPayload>(drag_id()));
        }
    }

    // --- Apply deferred actions -----------------------------------------------------------------
    if let Some((shapes, target)) = move_request {
        local_changed |= objects::move_to_layer(d, &shapes, target);
    }
    if let Some(id) = select_layer_id {
        *sel = objects::select_layer(d, id);
    }
    if let Some(id) = delete_layer_id {
        local_changed |= objects::delete_layer(d, id);
        collapsed.set.remove(&id);
        collapsed_changed = true;
    }

    ui.data_mut(|x| match rename {
        Some(r) => x.insert_temp(rename_id(), r),
        None => x.remove::<RenameTarget>(rename_id()),
    });
    if let Some(a) = anchor { ui.data_mut(|x| x.insert_temp(anchor_id(), a)); }
    if collapsed_changed {
        collapsed.ver = collapsed.ver.wrapping_add(1);
        ui.data_mut(|x| x.insert_temp(collapsed_id(), collapsed));
        ui.data_mut(|x| x.remove::<Arc<ObjTreeMemo>>(memo_id()));
    }

    crate::hoverlink::loops(ui.ctx(), putiacnc_core::ids::positions(d, &hovered_shapes.into_iter().collect()));

    // --- Conditional footer notices (no permanent chrome when nothing is hidden) -----------------
    if memo.tree.hidden_objects > 0 {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.weak(tr_n(memo.tree.hidden_objects as u64, "{n} hidden object", "{n} hidden objects"));
            if ui.small_button(tr("Show all"))
                .on_hover_text(tr("Show every object the object list hid (hidden layers stay hidden)"))
                .clicked()
            {
                let all: Vec<u64> = d.loops.iter().map(|l| l.id).chain(d.instances.iter().map(|i| i.id)).collect();
                local_changed |= objects::set_hidden(d, &all, false);
            }
        });
    }
    if memo.tree.any_layer_hidden || memo.tree.hidden_objects > 0 {
        ui.add(egui::Label::new(
            egui::RichText::new(tr("Hidden layers and objects are still cut by the operations that use them.")).weak().small()
        ).wrap(true));
    }

    if local_changed {
        *changed = true;
        ui.data_mut(|x| x.remove::<Arc<ObjTreeMemo>>(memo_id()));
    }
    action
}

fn format_ops(row: &Row, op_names: &std::collections::HashMap<i64, String>) -> String {
    let names: Vec<&str> = row.ops.iter().filter_map(|id| op_names.get(id).map(String::as_str)).collect();
    names.join(", ")
}

/// Compact inline suffix: avoids repeating shape kind when the geometry icon already conveys it.
fn compact_detail(row: &Row, ops_text: &str) -> String {
    match row.row_kind {
        RowKind::Group | RowKind::Part => {
            if ops_text.is_empty() { row.kind.clone() } else { format!("{} · {ops_text}", row.kind) }
        }
        RowKind::PartInstance if row.skipped => {
            if ops_text.is_empty() { tr("Skipped").to_string() } else { format!("{} · {ops_text}", tr("Skipped")) }
        }
        _ => ops_text.to_string(),
    }
}

fn object_tooltip(
    row: &Row,
    ops_text: &str,
    layer_names: &std::collections::HashMap<i64, String>,
) -> String {
    let is_part_row = row.part.is_some() || row.instance;
    let mut meta = if is_part_row {
        row.kind.clone()
    } else {
        let layer_desc = match &row.layer {
            LayerRef::Single(id) => layer_names.get(id).cloned().unwrap_or_default(),
            LayerRef::Mixed(ids) => {
                let names: Vec<String> = ids.iter().filter_map(|id| layer_names.get(id).cloned()).collect();
                tr_f("Mixed layers ({layers})", &[("layers", &names.join(", "))])
            }
        };
        if layer_desc.is_empty() { row.kind.clone() } else { format!("{} · {layer_desc}", row.kind) }
    };
    if row.skipped { meta = format!("{meta} · {}", tr("Skipped")); }
    if !ops_text.is_empty() { meta = format!("{meta} · {ops_text}"); }
    let tip = if row.hidden || row.layer_hidden {
        tr("Hidden: show it to select it. Double-click to rename.")
    } else if is_part_row {
        tr("Click to select, Ctrl+click to toggle, Shift+click for range, double-click to rename.")
    } else {
        tr("Click to select, Ctrl+click to toggle, Shift+click for range, drag to move between layers, double-click to rename.")
    };
    format!("{}\n{meta}\n{tip}", row.label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use putiacnc_core::shapes;

    fn run(ctx: &egui::Context, d: &mut ProjectData, sel: &mut BTreeSet<u64>, events: Vec<egui::Event>, time: f64) -> (bool, Vec<(String, Pos2)>) {
        let mut changed = false;
        let out = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 700.0))), time: Some(time), events, ..Default::default() }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| { let _ = section(ui, d, sel, 0, &mut changed); });
        });
        let mut text = Vec::new();
        for s in out.shapes { if let egui::Shape::Text(t) = s.shape { text.push((t.galley.text().to_string(), t.pos + Vec2::new(10.0, t.galley.size().y / 2.0))); } }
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
    fn the_search_box_narrows_the_rows_and_restores_collapse_state_when_cleared() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_rect([0.0, 0.0], [100.0, 60.0], 0.0, 0), shapes::new_circle([10.0, 10.0], 2.0, 0), shapes::new_circle([90.0, 10.0], 2.0, 0)];
        putiacnc_core::ids::normalize(&mut d);
        objects::set_name(&mut d, &[1], "Mounting hole A");
        objects::set_name(&mut d, &[2], "Mounting hole B");
        let ctx = egui::Context::default();
        // Collapse Layer 0 before searching
        ctx.data_mut(|x| x.insert_temp(collapsed_id(), CollapsedState { ver: 1, set: [0].into_iter().collect() }));
        let mut sel = BTreeSet::new();
        let (_, collapsed_text) = run(&ctx, &mut d, &mut sel, vec![], 0.1);
        assert!(!collapsed_text.iter().any(|(s, _)| s.starts_with("Mounting hole A")), "collapsed layer hides children");

        // Search auto-reveals matches across collapsed layers
        set_query(&ctx, "mounting".to_string());
        let (_, text) = run(&ctx, &mut d, &mut sel, vec![], 0.2);
        assert!(text.iter().any(|(s, _)| s.starts_with("Mounting hole A")));
        assert!(!text.iter().any(|(s, _)| s.starts_with("Rectangle 1")), "{text:?}");

        // Clearing search restores prior collapsed state
        set_query(&ctx, String::new());
        let (_, restored_text) = run(&ctx, &mut d, &mut sel, vec![], 0.3);
        assert!(!restored_text.iter().any(|(s, _)| s.starts_with("Mounting hole A")), "clearing search restores collapsed state");
    }

    #[test]
    fn clicking_layer_changes_active_layer_without_changing_object_selection() {
        let mut d = shapes::blank_project().data;
        d.loops = vec![shapes::new_circle([10.0, 10.0], 3.0, 0)];
        putiacnc_core::ids::normalize(&mut d);
        let lay2 = d.add_layer("Guides");
        let ctx = egui::Context::default();
        let mut sel: BTreeSet<u64> = [d.loops[0].id].into_iter().collect();
        let mut t = 0.0;
        for _ in 0..2 { t += 0.1; run(&ctx, &mut d, &mut sel, vec![], t); }
        let changed = click(&ctx, &mut d, &mut sel, "Guides", &mut t, egui::Modifiers::NONE, false);
        assert!(changed);
        assert_eq!(d.active_layer, lay2);
        assert_eq!(sel, [d.loops[0].id].into(), "object selection stays untouched");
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
