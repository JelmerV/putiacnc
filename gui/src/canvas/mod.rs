//! The 2D drawing canvas: view control, drawing tools, selection and keyboard shortcuts.
use crate::app::{App, Document, Drag, DrawKind, Mode, NodeDrag, Toolpaths, View};
use crate::icons::{icon_button, Icon};
use crate::theme::op_color;
use eframe::egui::{self, Color32, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use putiacnc_core::shapes;
mod draw;
mod handles;
mod measure;
mod backdrop;
mod nodes;
mod palette;
mod rulers;
mod snap;
#[cfg(test)]
mod snap_tests;
#[cfg(test)]
pub(crate) fn rulers_tick_step(scale: f32, k: f64) -> (f64, usize) { rulers::tick_step(scale, k) }
mod tabs;
mod trim;
use self::draw::*;
use self::measure::*;
use self::backdrop::*;
use self::handles::*;
use self::nodes::*;
use self::palette::*;
use self::rulers::*;
use self::snap::*;
use self::tabs::*;
use self::trim::*;

pub(super) fn finish_poly(app: &mut App, close: bool) {
    let op = 0;
    let pts = std::mem::take(&mut app.canvas.poly);
    if let Some(l) = shapes::new_poly(&pts, close, op) { app.add_loop(l); }
}


pub fn handle_keys(ctx: &egui::Context, app: &mut App) {
    // a right-click on the drawing counts as Esc: it is fed in as the key, so every place that listens for Esc answers it
    if std::mem::take(&mut app.ui.esc_request) {
        ctx.input_mut(|i| i.events.push(egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE }));
    }
    if ctx.wants_keyboard_input() || crate::widgets::numeric_escape(ctx) { return; }
    // the shortcuts of the action list (`app::actions`, run by `App::action_keyboard`) are taken before this; what is left here
    // are the keys that mean something only inside a mode or a drag: Esc, Enter and C while drawing a line, the arrows
    // while tabs are being placed the other shortcuts (and Del) are off; Esc ends the mode
    if app.canvas.tab_edit.is_some() {
        if ctx.input(|i| i.key_pressed(Key::Escape)) { app.canvas.tab_edit = None; }
        return;
    }
    if app.canvas.node_edit.is_some() { node_keys(ctx, app); return; }
    let (esc, enter, c, up, down, left, right, shift) = ctx.input(|i| {
        let free = !i.modifiers.command && !i.modifiers.alt;
        (
            i.key_pressed(Key::Escape), i.key_pressed(Key::Enter), free && i.key_pressed(Key::C),
            i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::ArrowRight),
            i.modifiers.shift,
        )
    });
    if app.canvas.mode == Mode::Line && !app.canvas.poly.is_empty() {
        if enter { finish_poly(app, false); }
        else if c { finish_poly(app, true); }
    }
    if esc {
        // an open tool dialog (fillet, offset, array, combine, clean up) is closed first; the selection stays for the next press
        if app.tools.corners.open || app.tools.offset.open || app.tools.combine.open || app.tools.array.open || app.tools.clean.open {
            app.tools.corners.open = false; app.tools.offset.open = false; app.tools.combine.open = false; app.tools.array.open = false; app.tools.clean.open = false;
        }
        else if !app.canvas.poly.is_empty() { app.canvas.poly.clear(); }
        else if !app.canvas.measure.is_empty() { app.canvas.measure.clear(); }
        else if !matches!(app.canvas.drag, Drag::None) { app.canvas.drag = Drag::None; }
        else if app.canvas.rotate_mode { app.canvas.rotate_mode = false; app.canvas.rot_pivot = None; } // leaves rotate handles, keeps the selection
        else if !app.doc.selection().is_empty() || !app.ui.op_sel.is_empty() { app.doc.sel_mut().clear(); app.ui.op_sel.clear(); }
        else if app.part_editing() && app.canvas.mode == Mode::Select { app.finish_part_edit(); } // Esc with nothing left to cancel: Done
        else { app.canvas.mode = Mode::Select; }
    }
    let step = if app.canvas.snap.snap_on { app.canvas.snap.snap_mm } else { 1.0 } * if shift { 10.0 } else { 1.0 };
    let (dx, dy) = ((right as i32 - left as i32) as f64 * step, (up as i32 - down as i32) as f64 * step);
    if (dx != 0.0 || dy != 0.0) && app.ui.canvas_policy().move_shapes { app.nudge(dx, dy); }
}

/// The clamp under `w`, unless a drawing shape is there (shapes win: their edge, or the inside of a selected one).
pub(super) fn clamp_at(app: &App, w: [f64; 2], tol: f64) -> Option<usize> {
    let d = app.doc.data();
    let on_shape = d.loops.iter().any(|l| shapes::dist_to_loop(l, w) <= tol) || d.loops.iter().any(|l| app.doc.selection().contains(&l.id) && shapes::point_in_loop(l, w));
    if on_shape { return None; }
    if !app.canvas.overlays.clamps { return None; }
    d.clamps.iter().rposition(|c| w[0] >= c.x && w[0] <= c.x + c.w && w[1] >= c.y && w[1] <= c.y + c.h)
}

/// The scale and offset that frame the stock, plus the machine work area when it is shown, in `rect` (the free band between the
/// palette at the top and the hint at the bottom). Fit is independent of the actual-size zoom percentage.
pub(super) fn fit_view(app: &App, rect: Rect) -> (f32, Vec2) {
    let (sw, sh) = (app.doc.data().stock.w, app.doc.data().stock.h);
    let (mut bw, mut bh) = (sw, sh);
    if app.canvas.overlays.machine_area { if let Some(m) = &app.doc.data().machine { bw = bw.max(m.x); bh = bh.max(m.y); } }
    // the palette floats over the top of the canvas and the hint over the bottom: frame the stock in the free band between them
    let (top, bottom) = (62.0 + app.canvas.palette_extra, 50.0);
    let avail = rect.height() - top - bottom;
    let (band, top) = if avail >= rect.height() * 0.4 { (avail, top) } else { (rect.height(), 0.0) };
    let sx = rect.width() / (bw as f32 * 1.12);
    let sy = band / (bh as f32 * 1.12);
    let scale = sx.min(sy).max(0.01);
    (scale, Vec2::new(rect.width() / 2.0 - bw as f32 * scale / 2.0, top + band / 2.0 + bh as f32 * scale / 2.0))
}

/// Zoom the drawing by `f` about the middle of the canvas (the buttons and keys; the wheel and pinch zoom about the pointer).
pub(super) fn zoom_centre(canvas: &mut crate::app::CanvasState, rect: Rect, f: f32) {
    let (s, o) = crate::zoomcard::zoom_about(canvas.scale, canvas.offset, rect.size() / 2.0, f, 0.05, 500.0);
    canvas.scale = s; canvas.offset = o; canvas.view_touched = true;
}

impl App {
    /// Pick a drawing tool, as the palette buttons, the Draw menu, the command palette and the tool keys do (a drag in progress
    /// is dropped).
    pub fn choose_tool(&mut self, m: Mode) { self.canvas.drag = Drag::None; set_mode(self, m); }
}

pub use self::backdrop::scale_dialog;
pub fn canvas(ui: &mut Ui, app: &mut App) {
    let ctx = ui.ctx().clone();
    // the step's rules: Operations draws nothing and moves nothing unless Arrange is on
    let policy = app.ui.canvas_policy();
    if !policy.draw && !matches!(app.canvas.mode, Mode::Select | Mode::Measure) { app.choose_tool(Mode::Select); }
    if !policy.edit_points && app.canvas.node_edit.is_some() { app.canvas.node_edit = None; app.canvas.node_drag = NodeDrag::None; }
    if !policy.tabs && app.canvas.tab_edit.is_some() { app.canvas.tab_edit = None; }
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = resp.rect;
let (sw, sh) = (app.doc.data().stock.w, app.doc.data().stock.h);
    let zr = app.doc.data().stock.zr.clone();
    let zero = (match zr.as_str() { "lr" | "ur" => sw, "c" => sw / 2.0, _ => 0.0 }, match zr.as_str() { "ul" | "ur" => sh, "c" => sh / 2.0, _ => 0.0 });

    // the tool palette wrapped to another row (or back): frame the stock again below it, unless the view was moved by hand
    if !app.canvas.view_touched && (app.canvas.palette_extra - app.canvas.fit_extra).abs() > 0.5 { app.canvas.fit_pending = true; }
    // beside the 3D view, the keys go to whichever the pointer is over
    let mine = !app.pointer_in_3d(&ctx);
    let key_act = if mine { crate::zoomcard::keys(&ctx) } else { None };
    if app.canvas.fit_pending || key_act == Some(crate::zoomcard::Act::Fit) || (mine && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::F))) {
        let (scale, offset) = fit_view(app, rect);
        app.canvas.scale = scale; app.canvas.offset = offset;
        app.canvas.fit_pending = false; app.canvas.fit_extra = app.canvas.palette_extra; app.canvas.view_touched = false;
    }
    if let Some(crate::zoomcard::Act::By(f)) = key_act { zoom_centre(&mut app.canvas, rect, f); }
    if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) { app.canvas.offset += resp.drag_delta(); app.canvas.view_touched = true; }
    // the closed hand from the moment the button goes down, so the pan is easy to find and to recognise
    if (resp.hovered() || resp.dragged()) && ctx.input(|i| i.pointer.button_down(PointerButton::Secondary) || i.pointer.button_down(PointerButton::Middle)) { ctx.set_cursor_icon(egui::CursorIcon::Grabbing); }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let ns = (app.canvas.scale * (scroll * 0.0015).exp()).clamp(0.05, 500.0);
            if let Some(m) = resp.hover_pos() {
                let local = m - rect.min;
                app.canvas.offset = local - (local - app.canvas.offset) * (ns / app.canvas.scale);
            }
            app.canvas.scale = ns; app.canvas.view_touched = true;
        }
        // a pinch on a trackpad, or Ctrl and the wheel
        let pinch = crate::zoomcard::pinch(&ctx);
        if (pinch - 1.0).abs() > 1e-4 {
            if let Some(m) = resp.hover_pos() {
                let (ns, no) = crate::zoomcard::zoom_about(app.canvas.scale, app.canvas.offset, m - rect.min, pinch, 0.05, 500.0);
                app.canvas.scale = ns; app.canvas.offset = no; app.canvas.view_touched = true;
            }
        }
    }
    // the rotate handles belong to one selection; a different selection ends them (Esc is handled with the other keys)
    if app.doc.selection() != &app.canvas.rot_sel { app.canvas.rotate_mode = false; app.canvas.rot_pivot = None; app.canvas.rot_sel = app.doc.selection().clone(); }
    if app.canvas.mode != Mode::Select { app.canvas.rotate_mode = false; }
    let view = View { scale: app.canvas.scale, offset: app.canvas.offset, origin: rect.min };
    let hover_w = resp.hover_pos().map(|p| view.s2w(p));
    // one reading of the pointer and the keys for the whole frame: the press (anchors), the release (commits) and the live keys
    let input = FrameInput::read(&ctx, app, &view, rect);
    // the pointer of a gesture: on the frame of the release, where the button came up
    let pointer_w = input.pointer;
    let keys = input.keys;
    let shift = keys.shift;
    let cycle_pick = input.mods.alt || input.mods.ctrl;
    let tol = 6.0 / app.canvas.scale as f64;
    let hover_ids=if app.canvas.mode==Mode::Select && matches!(app.canvas.drag,Drag::None) {hover_w.and_then(|p|app.pick_shape(p,tol)).and_then(|h|{let d=app.doc.data();d.loops.iter().chain(d.parts.iter().flat_map(|p|p.loops.iter())).find(|l| l.id == h)}).map(|l|l.ops.clone()).unwrap_or_default()} else {vec![]};
    crate::hoverlink::shape(&ctx,hover_ids);
    let hover_ops=crate::hoverlink::ids(&ctx);
    let hover_op=crate::hoverlink::hovered_operation(&ctx);
    let mut clamp_hot: Option<usize> = None;
    let prim = PointerButton::Primary;
    // object snap: ten pixels of reach, never to the shapes that are being moved or edited
    app.canvas.snap.tol_mm = 10.0 / app.canvas.scale as f64;
    app.canvas.snap_hit.set(None);
    let moving_sel = matches!(app.canvas.drag, Drag::Move { .. } | Drag::Resize { .. } | Drag::Rotate { .. });
    app.canvas.snap.skip = match (&app.canvas.drag, app.canvas.node_edit) {
        (Drag::Move { .. } | Drag::Resize { .. } | Drag::Rotate { .. }, _) => putiacnc_core::ids::positions(app.doc.data(), app.doc.selection()),
        (_, Some(id)) => app.doc.data().loops.iter().position(|l| l.id == id).into_iter().collect(),
        _ => Vec::new(),
    };
    // the placed Parts are snap targets too (not the ones being moved): worked out once per frame
    app.canvas.snap.extra = if app.canvas.snap.osnap_on && !app.doc.data().instances.is_empty() {
        let skip = if moving_sel { app.doc.selection().clone() } else { Default::default() };
        app.instance_snap_shapes(&skip)
    } else { Vec::new() };

    // ---------------------------------------------------------------- interaction
    // tab placement only makes sense for a manual-tab operation that still exists
    let editing_tabs = app.canvas.tab_edit.filter(|id| app.doc.data().ops.iter().any(|o| o.id == *id && o.p.tabs && o.p.tab_pts.is_some()));
    if editing_tabs.is_none() { app.canvas.tab_edit = None; }
    if editing_tabs.is_some() { app.canvas.node_edit = None; }
    let editing_nodes = app.canvas.node_edit.filter(|&id| app.doc.data().loops.iter().any(|l| l.id == id));
    if editing_nodes.is_none() { app.canvas.node_edit = None; app.canvas.node_drag = NodeDrag::None; }
    // the Array window is waiting for a click on the shape the copies should follow
    let picking_path = app.tools.array.open && app.tools.array.picking;
    if picking_path && resp.clicked_by(prim) {
        if let Some(h) = hover_w.and_then(|w| app.pick_shape(w, tol)) { app.tools.array.path = Some(h); app.tools.array.picking = false; }
    }
    let interaction_mode = if editing_tabs.is_some() || editing_nodes.is_some() || picking_path { None } else { Some(app.canvas.mode) };
    if let Some(op_id) = editing_tabs { tab_interaction(&ctx, app, &resp, &view, op_id, hover_w, pointer_w); }
    if let Some(li) = editing_nodes { node_interaction(&ctx, app, &resp, &view, li, hover_w, &input, tol); }
    // a right-click (not a right-drag, which pans) is Esc; the line tool and tab placement have their own use of it, handled where they are
    // in the Select tool a right-click on a shape opens the menu of the selection (selecting the shape first if it is not selected)
    let on_shape = if resp.clicked_by(PointerButton::Secondary) && app.canvas.mode == Mode::Select && editing_tabs.is_none() && editing_nodes.is_none() && matches!(app.canvas.drag, Drag::None) {
        hover_w.and_then(|w| app.pick_shape(w, tol))
    } else { None };
    if let Some(h) = on_shape {
        if !app.doc.selection().contains(&h) { app.doc.set_selection(app.text_siblings(h).into_iter().collect()); }
        app.canvas.ctx_menu = resp.interact_pointer_pos();
    } else if resp.clicked_by(PointerButton::Secondary) && editing_tabs.is_none() && app.canvas.mode != Mode::Line { app.canvas.ctx_menu = None; app.ui.esc_request = true; }
    selection_menu(&ctx, app);
    // the tool or its options changed in the middle of a drawing drag: drop it rather than make another shape
    if let Drag::Draw { kind, .. } = app.canvas.drag { if interaction_mode.is_none() || draw_kind(app) != Some(kind) { app.canvas.drag = Drag::None; } }
    match interaction_mode {
        None => {}
        Some(Mode::Select) => {
            if resp.drag_started_by(prim) {
                // what the press takes (box-select with Shift, or the shape, clamp, model or backdrop under it) follows the keys held
                // when the button went down; Shift pressed later constrains the drag that was taken
                let shift = input.drag_origin(&ctx, &view).map_or(shift, |p| p.keys.shift);
                let info = app.sel_info();
                let sel_bb = info.bbox.filter(|_| info.handles_apply && policy.move_shapes);
                let locked_sel = info.locked;
                if let (Some(ps), Some(b), false, true) = (ctx.input(|i| i.pointer.press_origin()), sel_bb, locked_sel, app.canvas.rotate_mode) {
                    let pivot = app.canvas.rot_pivot.unwrap_or([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
                    let w = view.s2w(ps);
                    if view.w2s(pivot).distance(ps) <= 10.0 {
                        app.canvas.drag = Drag::Pivot { start: w, orig: pivot };
                    } else if let Some(h) = hit_handle(&view, b, ps).filter(|h| h % 2 == 0) {
                        let _ = h;
                        let orig = app.doc.data().loops.iter().filter(|l| app.doc.selection().contains(&l.id)).map(|l| (l.id, l.clone())).collect();
                        app.canvas.drag = Drag::Rotate {
                            pivot, a0: (w[1] - pivot[1]).atan2(w[0] - pivot[0]),
                            orig,
                            tabs0: shapes::tab_positions(&app.doc.data().loops, &app.doc.data().ops, app.doc.selection()),
                            total: 0.0,
                        };
                    }
                }
                if let (Some(ps), Some(b), false, false) = (ctx.input(|i| i.pointer.press_origin()), sel_bb, locked_sel, app.canvas.rotate_mode) {
                    if let Some(h) = hit_handle(&view, b, ps) {
                        let w = view.s2w(ps);
                        let hw = handle_world(b, h);
                        app.canvas.drag = Drag::Resize {
                            handle: h, start_bbox: b, grab: [hw[0] - w[0], hw[1] - w[1]],
                            orig: app.doc.data().loops.iter().filter(|l| app.doc.selection().contains(&l.id)).map(|l| (l.id, l.clone())).collect(),
                        };
                    }
                }
                if let (Some(w), false) = (ctx.input(|i| i.pointer.press_origin()).map(|p| view.s2w(p)), matches!(app.canvas.drag, Drag::Resize { .. } | Drag::Rotate { .. } | Drag::Pivot { .. })) {
                    let loops = &app.doc.data().loops;
                    let edge = loops.iter()
                        .map(|l| (l.id, shapes::dist_to_loop(l, w)))
                        .filter(|(_, d)| *d <= tol)
                        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| app.doc.selection().contains(&b.0).cmp(&app.doc.selection().contains(&a.0))))
                        .map(|(id, _)| id);
                    let hit = edge.or_else(|| loops.iter().find(|l| app.doc.selection().contains(&l.id) && shapes::point_in_loop(l, w)).map(|l| l.id))
                        .or_else(|| app.pick_shape(w, tol));
                    match hit {
                        Some(h) => {
                            if !app.doc.selection().contains(&h) { let sib = app.text_siblings(h); if !shift { app.doc.sel_mut().clear(); } app.doc.sel_mut().extend(sib); }
                            if let Some(b) = putiacnc_core::parts::selection_bbox(app.doc.data(), app.doc.selection()) {
                                // a locked drawing is selected but stays where it is
                                // pick-safe (Operations without Arrange): the press selects and moves nothing
                                app.canvas.drag = if app.sel_locked() || !policy.move_shapes { Drag::None } else { Drag::Move { start: w, anchor: [b[0], b[1]], applied: [0.0, 0.0] } };
                            }
                        }
                        // empty space over the 3D model drags the model (Shift box-selects instead)
                        None if !shift && policy.clamps && clamp_at(app, w, tol).is_some() => {
                            let idx = clamp_at(app, w, tol).unwrap_or(0);
                            let cl = &app.doc.data().clamps[idx];
                            app.canvas.drag = Drag::Clamp { idx, start: w, orig: [cl.x, cl.y] };
                        }
                        None if policy.move_shapes && bd_press(app, &view, w, ctx.input(|i| i.pointer.press_origin()).unwrap_or_default(), shift) => {}
                        None => {
                            let over_model = app.doc.data().relief.as_ref().filter(|_| !shift && policy.move_shapes).filter(|r| { let (mw, mh) = r.size(); w[0] >= r.x && w[0] <= r.x + mw && w[1] >= r.y && w[1] <= r.y + mh }).map(|r| [r.x, r.y]);
                            app.canvas.drag = match over_model { Some(orig) => Drag::Relief { start: w, orig }, None => Drag::Box { start: w } };
                        }
                    }
                }
            }
            // the start marker of a profile's shape is grabbed before anything under it
            if resp.drag_started_by(prim) && policy.start_points {
                if let Some(id) = ctx.input(|i| i.pointer.press_origin()).and_then(|p| crate::startpt::hit(app, &view, p)) { app.canvas.drag = Drag::Start { id }; }
            }
            // a drag follows the pointer while it moves and once more where the button comes up (which can be a new position)
            let live = resp.dragged_by(prim) || resp.drag_stopped_by(prim);
            if live {
                if let (Drag::Start { id }, Some(cur)) = (&app.canvas.drag, pointer_w) { let id = *id; let inst = crate::startpt::instance_of(app, id); if crate::startpt::drag_to(&mut app.doc, id, inst, cur) { app.after_doc_edit(); } }
            }
            if live {
                if let (Drag::Resize { handle, start_bbox, grab, orig }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    // Alt already scales about the centre here, so only Ctrl (Cmd) suspends the snapping
                    let (nb, hit) = resized_bbox(app, *handle, *start_bbox, *grab, cur, keys);
                    app.canvas.snap_hit.set(hit);
                    let (sb, orig) = (*start_bbox, orig.clone());
                    let sel = app.doc.selection().clone();
                    app.edit_continuous(None, |d| {
                        let orig_map: std::collections::HashMap<u64, &putiacnc_core::model::LoopData> = orig.iter().map(|(id, l)| (*id, l)).collect();
                        for s in &mut d.loops { if let Some(l) = orig_map.get(&s.id) { *s = (*l).clone(); } }
                        let mut refs: Vec<&mut putiacnc_core::model::LoopData> = d.loops.iter_mut().filter(|l| sel.contains(&l.id)).collect();
                        shapes::fit_to_bbox(&mut refs, sb, nb);
                    });
                }
                if let (Drag::Rotate { pivot, a0, orig, tabs0, .. }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let (pivot, a0, orig, tabs0) = (*pivot, *a0, orig.clone(), tabs0.clone());
                    let mut deg = ((cur[1] - pivot[1]).atan2(cur[0] - pivot[0]) - a0).to_degrees();
                    // keep the turn within -180..180 so it does not jump at the half turn
                    while deg > 180.0 { deg -= 360.0; }
                    while deg < -180.0 { deg += 360.0; }
                    if keys.constrain() { deg = putiacnc_core::alignment::snap_angle(deg, 15.0); }
                    let sel = app.doc.selection().clone();
                    app.edit_continuous(None, |d| {
                        let orig_map: std::collections::HashMap<u64, &putiacnc_core::model::LoopData> = orig.iter().map(|(id, l)| (*id, l)).collect();
                        for s in &mut d.loops { if let Some(l) = orig_map.get(&s.id) { *s = (*l).clone(); } }
                        shapes::rotate_selection(&mut d.loops, &mut d.ops, &sel, pivot, deg, &tabs0);
                    });
                    app.canvas.drag = Drag::Rotate { pivot, a0, orig, tabs0, total: deg };
                }
                if let (Drag::Backdrop { start, orig }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let r = resolve_translation(app, *orig, *start, cur, keys);
                    app.canvas.snap_hit.set(r.hit);
                    let t = r.p;
                    if app.doc.data().backdrop.as_ref().is_some_and(|b| (b.x - t[0]).abs() > 1e-9 || (b.y - t[1]).abs() > 1e-9) {
                        app.edit_continuous(None, |d| if let Some(b) = d.backdrop.as_mut() { b.x = t[0]; b.y = t[1]; });
                    }
                }
                if let (Drag::BackdropSize { anchor, sx, sy }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let (anchor, sx, sy) = (*anchor, *sx, *sy);
                    if let Some(aspect) = app.doc.data().backdrop.as_ref().map(|b| b.aspect) {
                        let (x, y, w, hit) = backdrop_resize(app, anchor, sx, sy, aspect, cur, keys);
                        app.canvas.snap_hit.set(hit);
                        if app.doc.data().backdrop.as_ref().is_some_and(|b| (b.w - w).abs() > 1e-9 || (b.x - x).abs() > 1e-9 || (b.y - y).abs() > 1e-9) {
                            app.edit_continuous(None, |d| if let Some(b) = d.backdrop.as_mut() { b.w = w; b.x = x; b.y = y; });
                        }
                    }
                }
                if let (Drag::Relief { start, orig }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let r = resolve_translation(app, *orig, *start, cur, keys);
                    app.canvas.snap_hit.set(r.hit);
                    let t = r.p;
                    let moved = app.doc.data().relief.as_ref().is_some_and(|r| (r.x - t[0]).abs() > 1e-9 || (r.y - t[1]).abs() > 1e-9);
                    if moved {
                        app.edit_continuous(None, |d| if let Some(r) = d.relief.as_mut() { r.x = t[0]; r.y = t[1]; });
                    }
                }
                if let (Drag::Clamp { idx, start, orig }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let r = resolve_translation(app, *orig, *start, cur, keys);
                    app.canvas.snap_hit.set(r.hit);
                    let (idx, t) = (*idx, r.p);
                    let moved = app.doc.data().clamps.get(idx).is_some_and(|c| (c.x - t[0]).abs() > 1e-9 || (c.y - t[1]).abs() > 1e-9);
                    if moved {
                        app.edit_continuous(None, |d| if let Some(c) = d.clamps.get_mut(idx) { c.x = t[0]; c.y = t[1]; });
                    }
                }
                if let (Drag::Pivot { start, orig }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let r = resolve_translation(app, *orig, *start, cur, keys);
                    app.canvas.snap_hit.set(r.hit);
                    app.canvas.rot_pivot = Some(r.p);
                }
                if let (Drag::Move { start, anchor, applied }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                    let (start, anchor, applied) = (*start, *anchor, *applied);
                    let t = move_target(app, start, anchor, applied, cur, keys);
                    let desired = [t[0] - anchor[0], t[1] - anchor[1]];
                    let step = [desired[0] - applied[0], desired[1] - applied[1]];
                    if step[0].abs() > 1e-9 || step[1].abs() > 1e-9 {
                        let sel = app.doc.selection().clone();
                        app.edit_continuous(None, |d| putiacnc_core::parts::translate_selection(d, &sel, step[0], step[1]));
                        if let Some(p) = app.canvas.rot_pivot.as_mut() { p[0] += step[0]; p[1] += step[1]; }
                        app.canvas.drag = Drag::Move { start, anchor, applied: desired };
                    }
                }
            }
            if resp.drag_stopped_by(prim) {
                if let (Drag::Box { start }, Some(end)) = (&app.canvas.drag, pointer_w) {
                    let r = [start[0].min(end[0]), start[1].min(end[1]), start[0].max(end[0]), start[1].max(end[1])];
                    if !shift { app.doc.sel_mut().clear(); }
                    let d = app.doc.data();
                    let boxed: Vec<u64> = d.loops.iter()
                        .filter(|l| (if end[0] < start[0] { shapes::touches_box(l, r) } else { shapes::inside_box(l, r) }) && !d.shape_hidden(l) && !d.shape_locked(l))
                        .map(|l| l.id).collect();
                    app.doc.sel_mut().extend(boxed);
                    // placed Parts: whole instances, or in Operations their features
                    let insts = if policy.features { putiacnc_core::parts::features_in_box(app.doc.data(), r, end[0] < start[0]) } else { putiacnc_core::parts::instances_in_box(app.doc.data(), r, end[0] < start[0]) };
                    app.doc.sel_mut().extend(insts);
                    app.expand_text_selection();
                }
                app.canvas.drag = Drag::None;
            }
            // a double click on the start marker puts the start back to automatic (and does not open the point editor)
            let start_reset = resp.double_clicked_by(prim) && resp.interact_pointer_pos().and_then(|p| crate::startpt::hit(app, &view, p)).map(|id| { if crate::startpt::reset(&mut app.doc, id) { app.after_doc_edit(); } }).is_some();
            if resp.double_clicked_by(prim) && !cycle_pick && !start_reset {
                if let Some(h) = hover_w.and_then(|w| app.pick_shape(w, tol)) {
                    // a placed Part opens in the Part editor (Design)
                    if app.doc.data().instances.iter().any(|i| i.id == h) {
                        if policy.move_shapes { app.enter_part_edit(h); }
                    } else if putiacnc_core::parts::part_of_shape(app.doc.data(), h).is_some() {
                        // a Part's feature in Operations: its shape is edited in the Part editor (Design)
                    } else {
                        // placed text opens in the Text window; everything else in the node editor
                        let text = app.doc.data().loops.iter().find(|l| l.id == h).and_then(|l| l.grp).filter(|g| app.doc.data().groups.iter().any(|x| x.id == *g && x.text.is_some()));
                        match text { Some(g) => { app.doc.set_selection(app.text_siblings(h).into_iter().collect()); app.edit_text(g); } None => enter_node_edit(app, h) }
                    }
                }
            }
            if resp.clicked_by(prim) && (!resp.double_clicked() || cycle_pick) {
                if let Some(w) = hover_w {
                    let hit = if cycle_pick {
                        let hits = putiacnc_core::selection::pick_stack(app.doc.data(),w,tol);
                        let next = app.canvas.pick_cycle.as_ref().filter(|(at,prev,_)| (at[0]-w[0]).hypot(at[1]-w[1]) <= tol && *prev == hits)
                            .map_or(0, |(_,_,n)| (n+1)%hits.len().max(1));
                        let hit = hits.get(next).copied();
                        if hits.len()>1 { app.ui.note=Some(putiacnc_core::i18n::tr_f("Selected overlapping object {n} of {total}", &[("n",&(next+1)),("total",&hits.len())])); }
                        app.canvas.pick_cycle = Some((w,hits,next));
                        hit
                    } else { app.canvas.pick_cycle=None; app.pick_shape(w,tol) };
                    // a feature remembers the instance it was clicked on (its start marker and tabs are shown there)
                    if let Some(h) = hit.filter(|_| policy.features) {
                        if let Some((_, i)) = putiacnc_core::parts::pick_feature(app.doc.data(), w, tol).filter(|(s, _)| *s == h) { app.canvas.feature_inst = Some(i); }
                    }
                    match hit {
                        Some(h) => {
                            if shift {
                                let sib = app.text_siblings(h);
                                if app.doc.selection().contains(&h) { for i in sib { app.doc.sel_mut().remove(&i); } } else { app.doc.sel_mut().extend(sib); }
                            }
                            else if app.doc.selection().contains(&h) && !cycle_pick {
                                // clicking a selected shape again swaps the resize handles for rotate handles and back
                                // resize handles are for real shapes only: never for a locked drawing, and a selection of
                                // only drill points has none (a point keeps its size)
                                let handles = app.sel_info().handles_apply;
                                if handles && !app.sel_locked() {
                                    app.canvas.rotate_mode = !app.canvas.rotate_mode;
                                    app.canvas.rot_pivot = if app.canvas.rotate_mode {
                                        shapes::bbox_many(app.doc.data().loops.iter().filter(|l| app.doc.selection().contains(&l.id))).map(|b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])
                                    } else { None };
                                }
                            }
                            else { app.doc.set_selection(app.text_siblings(h).into_iter().collect()); }
                        }
                        None => if !shift { app.doc.sel_mut().clear(); },
                    }
                }
            }
        }
        Some(Mode::Node) => {
            // nothing is being edited yet: clicking a shape starts editing its points
            if resp.clicked_by(prim) {
                if let Some(h) = hover_w.and_then(|w| app.pick_shape(w, tol)) { enter_node_edit(app, h); }
            }
            if hover_w.is_some_and(|w| app.pick_shape(w, tol).is_some()) { ctx.set_cursor_icon(egui::CursorIcon::PointingHand); }
        }
        Some(Mode::Measure) => {
            if resp.clicked_by(prim) {
                if let Some(w) = pointer_w {
                    let q = measure_point(app, w, keys).p;
                    if app.canvas.measure.len() >= 2 { app.canvas.measure.clear(); }
                    app.canvas.measure.push(q);
                }
            }
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        Some(Mode::Trim) => {
            if resp.clicked_by(prim) {
                if let Some(w) = hover_w { if trim_click(&mut app.doc, app.canvas.shapes.trim_extend, w, 8.0 / app.canvas.scale as f64) { app.after_doc_edit(); } }
            }
        }
        Some(Mode::Text) => {
            if resp.clicked_by(prim) && app.tools.text.open && app.tools.text.flow == putiacnc_core::text::Flow::Shape {
                // along a shape the click chooses the shape to follow (the place comes from the shape, not from the click)
                if let Some(h) = hover_w.and_then(|w| app.pick_shape(w, tol)) {
                    if let Some(p) = crate::text::shape_path(app.doc.data(), h) { app.doc.set_selection([h].into_iter().collect()); app.tools.text.path = p; }
                }
            } else if resp.clicked_by(prim) {
                if let Some(w) = pointer_w { app.tools.text.pos = Some(resolve_point(app, w, keys.free()).p); app.tools.text.open = true; app.tools.text.focus = true; }
            }
        }
        Some(Mode::Point | Mode::Polygon | Mode::Rect | Mode::Ellipse) => {
            match draw_kind(app) {
                // shapes drawn by dragging: bolt circle (centre to first hole), grid of points (corner to corner), polygon, circle,
                // rectangle, ellipse. The anchor is snapped with the keys held when the button went down; the preview and the shape
                // made on release are the same reading of the drag (`draw::evaluate`).
                Some(kind) => {
                    if resp.drag_started_by(prim) {
                        if let Some(press) = input.drag_origin(&ctx, &view) { app.canvas.drag = Drag::Draw { start: draw_anchor(app, kind, press), kind }; }
                    }
                    if resp.drag_stopped_by(prim) {
                        if let (Drag::Draw { start, kind }, Some(cur)) = (&app.canvas.drag, pointer_w) {
                            let e = evaluate(app, *kind, *start, cur, keys);
                            commit_draw(app, e);
                        }
                        app.canvas.drag = Drag::None;
                    }
                }
                None => if resp.clicked_by(prim) {
                    if let Some(w) = pointer_w {
                        // points stay in the tool, so a row of holes is a row of clicks
                        let p = resolve_point(app, w, keys.free()).p;
                        let mut pt = [shapes::new_point(p, 0)];
                        app.stamp_layer(&mut pt);
                        app.edit(None, |d| d.loops.extend(pt));
                        app.doc.sel_mut().clear();
                    }
                },
            }
        }
        Some(Mode::Line) => {
            if resp.clicked_by(prim) {
                if let Some(w) = pointer_w {
                    let (r, close) = line_point(app, &view, w, keys);
                    if close { finish_poly(app, true); }
                    else {
                        if app.canvas.poly.last().is_none_or(|l| !same_point(*l, r.p)) { app.canvas.poly.push(r.p); }
                        if resp.double_clicked() { finish_poly(app, false); }
                    }
                }
            }
            if resp.clicked_by(PointerButton::Secondary) {
                if app.canvas.poly.len() >= 2 { finish_poly(app, false); } else if !app.canvas.poly.is_empty() { app.canvas.poly.clear(); } else { app.ui.esc_request = true; }
            }
        }
    }
    // a drawing drag that egui no longer reports (the button came up outside, the window lost the pointer) makes nothing
    if matches!(app.canvas.drag, Drag::Draw { .. }) && !resp.dragged() && !resp.drag_stopped() && app.canvas.press.is_none() { app.canvas.drag = Drag::None; }
    // the drawing drag, read once for the preview, the size readout, the marker and the coordinates
    let draw_eval = match (&app.canvas.drag, pointer_w) {
        (Drag::Draw { start, kind }, Some(cur)) => Some(evaluate(app, *kind, *start, cur, keys)),
        _ => None,
    };
    // where a placing tool would put a point now (before any click or drag): marker, coordinates, typed values
    let hover_target = if matches!(app.canvas.drag, Drag::None) && editing_nodes.is_none() && editing_tabs.is_none() && !picking_path {
        hover_w.and_then(|w| hover_target(app, &view, w, keys))
    } else { None };
    if let Some(e) = &draw_eval { app.canvas.snap_hit.set(e.active.hit); }
    if let Some(t) = &hover_target { app.canvas.snap_hit.set(t.hit); }

    // typed values: a click on the drawing drops them, a number typed over it opens the panel
    if resp.clicked() || resp.drag_started() { app.canvas.dyn_in = None; }
    let typed_at = hover_target.map(|t| t.p).or_else(|| pointer_w.map(|p| resolve_point(app, p, keys.free()).p));
    crate::dynin::drive(&ctx, app, resp.hovered(), typed_at, zero, rect);

    if app.canvas.mode == Mode::Select && editing_tabs.is_none() && editing_nodes.is_none() {
        if let Drag::Resize { handle, .. } = &app.canvas.drag { ctx.set_cursor_icon(handle_cursor(*handle)); }
        else if matches!(app.canvas.drag, Drag::Rotate { .. } | Drag::Pivot { .. } | Drag::Relief { .. } | Drag::Backdrop { .. }) { ctx.set_cursor_icon(egui::CursorIcon::Grabbing); }
        else if matches!(app.canvas.drag, Drag::BackdropSize { .. }) { ctx.set_cursor_icon(egui::CursorIcon::ResizeNeSw); }
        else if matches!(app.canvas.drag, Drag::Move { .. }) { ctx.set_cursor_icon(egui::CursorIcon::AllScroll); }
        else if let Drag::Clamp { idx, .. } = &app.canvas.drag { clamp_hot = Some(*idx); ctx.set_cursor_icon(egui::CursorIcon::Grabbing); }
        else if matches!(app.canvas.drag, Drag::None) && resp.hovered() && policy.clamps && hover_w.and_then(|w| clamp_at(app, w, tol)).is_some() {
            clamp_hot = hover_w.and_then(|w| clamp_at(app, w, tol));
            ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        else if matches!(app.canvas.drag, Drag::None) {
            let info = app.sel_info();
            let sel_bb = info.bbox.filter(|_| info.handles_apply && policy.move_shapes);
            let mut on_handle = false;
            if let (Some(ps), Some(b)) = (ctx.input(|i| i.pointer.latest_pos()), sel_bb) {
                if app.canvas.rotate_mode {
                    let pivot = app.canvas.rot_pivot.unwrap_or([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
                    if view.w2s(pivot).distance(ps) <= 10.0 || hit_handle(&view, b, ps).is_some_and(|h| h % 2 == 0) { ctx.set_cursor_icon(egui::CursorIcon::Grab); }
                } else if let Some(h) = hit_handle(&view, b, ps) { ctx.set_cursor_icon(handle_cursor(h)); on_handle = true; }
                if app.canvas.rotate_mode && (view.w2s(app.canvas.rot_pivot.unwrap_or([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0])).distance(ps) <= 10.0 || hit_handle(&view, b, ps).is_some_and(|h| h % 2 == 0)) { on_handle = true; }
            }
            // over a selected shape (its outline, or its inside): the four-way move cursor; unselected shapes keep the arrow
            if !on_handle && resp.hovered() {
                if let Some(w) = hover_w {
                    let loops = &app.doc.data().loops;
                    let edge = loops.iter().map(|l| (l.id, shapes::dist_to_loop(l, w))).filter(|(_, d)| *d <= tol)
                        .min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id);
                    let hit = edge.or_else(|| loops.iter().find(|l| app.doc.selection().contains(&l.id) && shapes::point_in_loop(l, w)).map(|l| l.id));
                    if hit.is_some_and(|h| app.doc.selection().contains(&h) && !app.loop_locked(h)) { ctx.set_cursor_icon(egui::CursorIcon::AllScroll); }
                }
            }
        }
    }

    // ---------------------------------------------------------------- painting
    let th = app.ui.theme;
    let dark = th.dark;
    // taken before `d` is borrowed: the memo behind `sel_info` needs `&mut app`, and `d` outlives this block
    let sel_info = app.sel_info();
    let part_ghosts = app.part_edit_ghosts();
    let d = app.doc.data();
    let to_s = |p: [f64; 2]| view.w2s(p);
    if app.canvas.snap.grid_on {
        let step_mm = if app.ui.disp_in {
            // inch mode: sixteenths-and-thirty-seconds first, then round inches
            [1.0 / 32.0, 1.0 / 8.0, 0.5, 1.0, 5.0, 20.0].into_iter().map(|s| s * 25.4).find(|s| s * app.canvas.scale as f64 >= 14.0).unwrap_or(25.4 * 100.0)
        } else { [1.0, 5.0, 10.0, 50.0, 100.0, 500.0].into_iter().find(|s| s * app.canvas.scale as f64 >= 14.0).unwrap_or(1000.0) };
        let tl = view.s2w(rect.left_top());
        let br = view.s2w(rect.right_bottom());
        let (x0, x1, y0, y1) = (tl[0], br[0], br[1], tl[1]);
        let gs = Stroke::new(1.0_f32, th.grid());
        let mut gx = (x0 / step_mm).floor() * step_mm;
        while gx <= x1 { painter.line_segment([to_s([gx, y0]), to_s([gx, y1])], gs); gx += step_mm; }
        let mut gy = (y0 / step_mm).floor() * step_mm;
        while gy <= y1 { painter.line_segment([to_s([x0, gy]), to_s([x1, gy])], gs); gy += step_mm; }
    }
    // machine work area, anchored at the stock's lower-left corner
    if app.canvas.overlays.machine_area {
        if let Some(m) = &d.machine {
            let (a, b) = (to_s([0.0, 0.0]), to_s([m.x, m.y]));
            let col = if dark { Color32::from_rgb(240, 170, 80) } else { Color32::from_rgb(200, 110, 20) };
            let pts = [a, Pos2::new(b.x, a.y), b, Pos2::new(a.x, b.y), a];
            painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, col), 8.0, 5.0));
            painter.text(Pos2::new(b.x - 6.0, b.y + 4.0), egui::Align2::RIGHT_TOP,
                format!("{}: {} × {}", m.name, crate::widgets::fmt_len(ui, m.x), crate::widgets::fmt_len(ui, m.y)), egui::TextStyle::Small.resolve(ui.style()), col);
        }
    }
    let sr = Rect::from_two_pos(to_s([0.0, 0.0]), to_s([sw, sh]));
    let mat = th.material(&d.stock.mat);
    painter.rect_filled(sr, 0.0, mat.fill);
    painter.rect_stroke(sr, 0.0, Stroke::new(1.5_f32, mat.stroke));
    // the Part editor: the rest of the drawing, the other instances of the Part among it, dimmed under the Part being edited
    if let Some(g) = &part_ghosts {
        painter.rect_filled(sr, 0.0, th.view().gamma_multiply(0.35));
        let col = th.shape_idle().gamma_multiply(0.4);
        for l in g.iter() {
            let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
            if pts.len() > 1 { painter.add(egui::Shape::line(pts, Stroke::new(1.2_f32, col))); }
            else if let Some(p) = pts.first() { painter.circle_stroke(*p, 3.0, Stroke::new(1.2_f32, col)); }
        }
    }
    // the backdrop: a picture to draw over, on the stock and under everything else
    if let Some(bd) = d.backdrop.as_ref().filter(|b| b.visible) {
        let key = std::sync::Arc::as_ptr(&bd.img) as *const u8 as usize ^ bd.img.len();
        if app.canvas.backdrop_tex.as_ref().is_none_or(|(k, _)| *k != key) {
            app.canvas.backdrop_tex = bd.rgba().map(|(w, h, px)| (key, ctx.load_texture("backdrop", egui::ColorImage::from_rgba_unmultiplied([w, h], &px), egui::TextureOptions::LINEAR)));
        }
        if let Some((_, tex)) = &app.canvas.backdrop_tex {
            let r = Rect::from_two_pos(to_s([bd.x, bd.y]), to_s([bd.x + bd.w, bd.y + bd.h()]));
            painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_white_alpha((bd.opacity.clamp(0.05, 1.0) * 255.0) as u8));
            // an unlocked backdrop shows its frame and corner handles (drag the picture to move it, a corner to resize it)
            if !bd.locked && app.canvas.mode == Mode::Select {
                let c = Color32::from_rgb(90, 170, 255);
                painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, c));
                for k in 0..4 { painter.rect(Rect::from_center_size(bd_corner(&view, bd, k), Vec2::splat(9.0)), 1.0, c, Stroke::new(1.0_f32, Color32::WHITE)); }
            }
        }
    }
    // separate pieces of stock (inlay plugs), beside the main one
    for (k, o) in d.ops.iter().enumerate() {
        let Some(pc) = o.p.piece.as_ref().filter(|_| o.p.kind == putiacnc_core::opkind::OpKind::Plug).map(|p| p.effective(&d.stock)) else { continue };
        let pm = th.material(&pc.mat);
        let r = Rect::from_two_pos(to_s([pc.x, pc.y]), to_s([pc.x + pc.w, pc.y + pc.h]));
        painter.rect_filled(r, 0.0, pm.fill);
        painter.rect_stroke(r, 0.0, Stroke::new(1.5_f32, pm.stroke));
        painter.text(r.left_top() + egui::vec2(0.0, -3.0), egui::Align2::LEFT_BOTTOM, format!("Plug piece, operation {}: {} × {} × {}{}", k + 1, crate::widgets::fmt_len(ui, pc.w), crate::widgets::fmt_len(ui, pc.h), crate::widgets::fmt_len(ui, pc.t), if pc.same { ", takes the place of the main stock" } else { "" }), egui::TextStyle::Small.resolve(ui.style()), th.shape_idle());
    }
    // clamps: keep-out rectangles on the table
    for (i, c) in d.clamps.iter().enumerate().filter(|_| app.canvas.overlays.clamps) {
        let r = Rect::from_two_pos(to_s([c.x, c.y]), to_s([c.x + c.w, c.y + c.h]));
        // a clamp the toolpath runs into (from the background checks; the last result stays up while a new one is worked out)
        let hit_by: Vec<usize> = app.tp.state.clamp_hits.iter().find(|h| h.0 == i).map(|h| h.1.clone()).unwrap_or_default();
        let hit = !hit_by.is_empty();
        painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(0xe0, 0x1b, 0x24, if hit { 130 } else { 55 }));
        painter.rect_stroke(r, 2.0, Stroke::new(if clamp_hot == Some(i) || hit { 3.0_f32 } else { 1.5_f32 }, Color32::from_rgb(0xe0, 0x1b, 0x24)));
        if hit {
            let ops: Vec<String> = hit_by.iter().map(|o| (o + 1).to_string()).collect();
            let tip = format!("Operation {} runs into this clamp", ops.join(", "));
            // the same warning sign as in the 3D preview, standing in the clamp's top right corner
            let c0 = r.right_top() + egui::vec2(-11.0, 23.0);
            crate::checkui::marker_sized(&painter, c0, false, "", 0.85);
            if hover_w.is_some() && resp.hovered() && ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| (p.x - c0.x).abs() < 11.0 && p.y > c0.y - 21.0 && p.y < c0.y + 3.0) && !ui.memory(|m| m.any_popup_open()) {
                egui::show_tooltip_text(ui.ctx(), egui::Id::new(("clamp_hit", i)), tip);
            }
        }
        painter.line_segment([r.left_top(), r.right_bottom()], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xe0, 0x1b, 0x24, 120)));
        painter.line_segment([r.right_top(), r.left_bottom()], Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0xe0, 0x1b, 0x24, 120)));
        painter.text(r.center_top() + egui::vec2(0.0, -3.0), egui::Align2::CENTER_BOTTOM, format!("Clamp {}", i + 1), egui::TextStyle::Small.resolve(ui.style()), Color32::from_rgb(0xe0, 0x1b, 0x24));
    }
    // the imported 3D model, as a shaded height map on the stock
    if let Some(rel) = &d.relief {
        let key = format!("{}|{}|{}|{}|{}", rel.name, rel.nx, rel.ny, rel.hm.len(), rel.hm.get(..48).unwrap_or("") );
        if app.canvas.relief_tex.as_ref().is_none_or(|(k, _)| *k != key) {
            let h = rel.heights();
            let step = (rel.nx.max(rel.ny) as f32 / 256.0).ceil().max(1.0) as usize;
            let (w, hh) = (rel.nx / step, rel.ny / step);
            let mut px = vec![Color32::TRANSPARENT; w * hh];
            for y in 0..hh { for x in 0..w {
                let mut m = 0f32;
                for dy in 0..step { for dx in 0..step { m = m.max(h[(y * step + dy) * rel.nx + x * step + dx]); } }
                let v = (55.0 + 185.0 * m) as u8;
                // image rows run top to bottom, the height map bottom to top
                px[(hh - 1 - y) * w + x] = Color32::from_rgba_unmultiplied(v, v, v, 215);
            } }
            let img = egui::ColorImage { size: [w, hh], pixels: px };
            app.canvas.relief_tex = Some((key, ctx.load_texture("relief", img, egui::TextureOptions::LINEAR)));
        }
        let (mw, mh) = rel.size();
        let r = Rect::from_two_pos(to_s([rel.x, rel.y]), to_s([rel.x + mw, rel.y + mh]));
        if let Some((_, tex)) = &app.canvas.relief_tex {
            painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, mat.stroke));
    }
    let (zx, zy) = match d.stock.zr.as_str() { "lr" => (sw, 0.0), "ul" => (0.0, sh), "ur" => (sw, sh), "c" => (sw / 2.0, sh / 2.0), _ => (0.0, 0.0) };
    let z = to_s([zx, zy]);
    painter.line_segment([z - Vec2::new(8.0, 0.0), z + Vec2::new(8.0, 0.0)], Stroke::new(2.0_f32, Color32::RED));
    painter.line_segment([z - Vec2::new(0.0, 8.0), z + Vec2::new(0.0, 8.0)], Stroke::new(2.0_f32, Color32::GREEN));

    let act_idx = d.ops.iter().position(|o| o.id == d.act);
    // the rows of the object list the pointer is over
    let hovered: std::collections::BTreeSet<usize> = crate::hoverlink::hovered_loops(&ctx).into_iter().collect();
    let listed: Vec<u64> = d.loops.iter().enumerate().filter(|(i, _)| hovered.contains(i)).map(|(_, l)| l.id).collect();
    draw_shapes_mesh(
        &painter,
        &view,
        app,
        d,
        &th,
        dark,
        hover_op,
        &hover_ops,
        &listed,
        editing_nodes,
    );
    // the History window's preview: where the shapes an undo touches would go back to, dashed
    for l in crate::hoverlink::hovered_ghosts(&ctx) {
        let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
        if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
        if pts.len() > 1 { painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, th.accent.gamma_multiply(0.8)), 6.0, 4.0)); }
        else if let Some(p) = pts.first() { painter.circle_stroke(*p, 5.0, Stroke::new(1.5_f32, th.accent.gamma_multiply(0.8))); }
    }
    // a hidden object the pointer is over in the object list is suggested, dashed, so it can still be found
    if !listed.is_empty() {
        let listed_set: std::collections::HashSet<u64> = listed.iter().copied().collect();
        for l in d.loops.iter().filter(|l| listed_set.contains(&l.id) && d.shape_hidden(l)) {
            let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
            if pts.len() > 1 { painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5_f32, th.accent), 5.0, 4.0)); }
        }
    }
    // the number of the operation on the shapes that belong to one, so the link does not rest on colour alone. Shapes of one operation
    // that lie close together (the letters of a text, a hole in its outline) share a single badge; huge drawings get none
    if app.canvas.overlays.badges && d.loops.len() <= 600 {
        let boxes: Vec<Option<(Vec<usize>, Rect)>> = d.loops.iter().map(|l| {
            if d.shape_hidden(l) { return None; }
            let k:Vec<usize>=d.ops.iter().enumerate().filter(|(_,o)|d.op_cuts(o,l)).map(|(k,_)|k).collect();
            if k.is_empty(){return None;}
            let b = shapes::bbox(l)?;
            Some((k, Rect::from_two_pos(to_s([b[0], b[1]]), to_s([b[2], b[3]]))))
        }).collect();
        let mut root: Vec<usize> = (0..boxes.len()).collect();
        fn find(r: &mut [usize], i: usize) -> usize { let mut i = i; while r[i] != i { r[i] = r[r[i]]; i = r[i]; } i }
        for i in 0..boxes.len() {
            let Some((ki, ri)) = &boxes[i] else { continue };
            for j in 0..i {
                let Some((kj, rj)) = &boxes[j] else { continue };
                // the letters of one text always share a badge; other shapes of an operation do when they lie close together compared with
                // their own size (so the grouping does not fall apart when the view is zoomed in)
                let same_group = d.loops[i].grp.is_some() && d.loops[i].grp == d.loops[j].grp;
                let reach = (0.4 * ri.width().max(ri.height()).min(rj.width().max(rj.height()))).max(10.0);
                if ki == kj && (same_group || ri.expand(reach).intersects(*rj)) { let (a, b) = (find(&mut root, i), find(&mut root, j)); root[a] = b; }
            }
        }
        let mut clusters: std::collections::BTreeMap<usize, (Vec<usize>, Rect)> = Default::default();
        for i in 0..boxes.len() {
            let Some((k, r)) = &boxes[i] else { continue };
            let rt = find(&mut root, i);
            clusters.entry(rt).and_modify(|(_, u)| *u = u.union(*r)).or_insert((k.clone(), *r));
        }
        for (k, r) in clusters.values() {
            // only specks too small to tell apart go without; the badge sits clear of the shape, so it does not hide a small one
            if !painter.clip_rect().intersects(*r) || (r.width() < 6.0 && r.height() < 6.0) { continue; }
            let col = op_color(k[0], dark);
            let lum = 0.299 * col.r() as f32 + 0.587 * col.g() as f32 + 0.114 * col.b() as f32;
            let ink = if lum > 150.0 { Color32::from_rgb(0x1e, 0x1e, 0x1e) } else { Color32::WHITE };
            let c = r.left_top() + Vec2::new(-12.0, -12.0);
            let label=k.iter().map(|k|(k+1).to_string()).collect::<Vec<_>>().join(",");
            let text=painter.layout_no_wrap(label,egui::FontId::proportional(10.0),ink);
            let size=Vec2::new((text.size().x+9.0).max(14.0),14.0);
            let badge=Rect::from_center_size(c,size);
            painter.rect_filled(badge.expand(1.5),8.5,th.view());painter.rect_filled(badge,7.0,col);
            painter.galley(badge.center()-text.size()/2.0,text,ink);
        }
    }
    // live ("virtual") array copies and the shapes of placed Part instances (`expand::for_display`): drawn dashed and muted,
    // following every change to their originals; an instance that is not cut is fainter still
    if !d.arrays.is_empty() || !d.instances.is_empty() {
        let previewing = app.tools.array.open && app.canvas.ghost.owner == "array";
        let shown = putiacnc_core::expand::for_display(d);
        for (shape, r) in shown.shapes.iter().zip(&shown.refs) {
            if previewing && r.cell.is_some_and(|c| app.tools.array.editing == Some(c.0)) { continue; }
            let preferred = app.canvas.solo_op.unwrap_or(d.act);
            let opi = d.ops.iter().position(|o| o.id == preferred && d.op_cuts(o, shape)).or_else(|| d.ops.iter().position(|o| d.op_cuts(o, shape)));
            let layer_col = if opi.is_none() { d.layers.iter().find(|x| x.id == d.layer_of(shape)).and_then(|x| x.rgb()).map(|c| Color32::from_rgb(c[0], c[1], c[2])) } else { None };
            let base = if app.doc.selection().contains(&r.shape) || r.instance.is_some_and(|i| app.doc.selection().contains(&i)) { th.shape_selected() } else { opi.map(|k| op_color(k, dark)).or(layer_col).unwrap_or(th.shape_idle()) };
            let solo_fade = if app.canvas.solo_op.is_some_and(|id| !d.ops.iter().any(|o| o.id == id && d.op_cuts(o, shape))) { 0.12 } else { 1.0 };
            // in Operations a placed Part's shapes are features to pick: drawn like shapes, lit by the operation under the pointer
            let feature = policy.features && r.instance.is_some() && r.cell.is_none();
            let hot_op = hover_op.and_then(|id| d.ops.iter().position(|o| o.id == id && d.op_cuts(o, shape)))
                .or_else(|| d.ops.iter().position(|o| hover_ops.contains(&o.id) && d.op_cuts(o, shape)));
            let base = hot_op.map_or(base, |k| op_color(k, dark));
            let strength = if hot_op.is_some() || feature { 1.0 } else { 0.55 };
            let col = base.gamma_multiply(strength * solo_fade * if r.skipped { 0.45 } else { 1.0 });
            if shapes::is_point(shape) {
                if let Some(b) = shapes::bbox(shape) {
                    let s = to_s([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
                    let st = Stroke::new(1.4_f32, col);
                    painter.circle_stroke(s, 4.0, st);
                    painter.line_segment([s - Vec2::new(7.0, 0.0), s + Vec2::new(7.0, 0.0)], st);
                    painter.line_segment([s - Vec2::new(0.0, 7.0), s + Vec2::new(0.0, 7.0)], st);
                }
                continue;
            }
            let mut pts: Vec<Pos2> = shape.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if shape.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
            if pts.len() < 2 { continue; }
            if feature && !r.skipped { painter.add(egui::Shape::line(pts, Stroke::new(if hot_op.is_some() { 2.4_f32 } else { 1.6_f32 }, col))); }
            else { painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.4_f32, col), 5.0, 3.5)); }
        }
    }
    // the preview of the tool whose dialog is open: what it would add or change
    for l in &app.canvas.ghost.loops {
        if shapes::is_point(l) { continue; }
        let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
        if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, th.accent)));
    }
    // a dashed box round each selected group, so it is plain which shapes belong together (when the group is the whole selection, the selection box says it)
    if editing_nodes.is_none() && !app.doc.selection().is_empty() && !app.group_is_whole_selection() {
        let mut ids: Vec<i64> = d.loops.iter().filter(|l| app.doc.selection().contains(&l.id)).filter_map(|l| l.ug).collect();
        ids.sort_unstable();
        ids.dedup();
        for g in ids {
            if let Some(b) = shapes::bbox_many(d.loops.iter().filter(|l| l.ug == Some(g))) {
                let r = Rect::from_two_pos(to_s([b[0], b[1]]), to_s([b[2], b[3]])).expand(2.0);
                let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.0_f32, th.shape_selected().gamma_multiply(0.7)), 5.0, 4.0));
            }
        }
    }
    if let Some(b) = sel_info.bbox.filter(|_| editing_nodes.is_none()) {
        let r = Rect::from_two_pos(to_s([b[0], b[1]]), to_s([b[2], b[3]])).expand(4.0);
        // a selected shape on a hidden layer is not drawn: its outline is only suggested, dashed, and the box says the same
        if sel_info.hidden.is_empty() {
            painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, th.shape_selected().gamma_multiply(0.3)));
        } else {
            let faint = Stroke::new(1.0_f32, th.shape_selected().gamma_multiply(0.6));
            let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(egui::Shape::dashed_line(&corners, faint, 4.0, 4.0));
            let hidden_set: std::collections::HashSet<u64> = sel_info.hidden.iter().copied().collect();
            for l in d.loops.iter().filter(|l| hidden_set.contains(&l.id)) {
                let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
                if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
                if pts.len() > 1 { painter.extend(egui::Shape::dashed_line(&pts, faint, 4.0, 4.0)); }
            }
        }
        if app.canvas.mode == Mode::Select && sel_info.handles_apply && policy.move_shapes && app.canvas.rotate_mode {
            // rotate handles: a round handle with a turning arrow on each corner, and the centre of rotation
            let acc = Stroke::new(1.5_f32, th.accent);
            for h in [0usize, 2, 4, 6] {
                let c = handle_screen(&view, b, h);
                painter.circle_filled(c, 6.5, th.view());
                painter.circle_stroke(c, 6.5, acc);
                // an arc of about 270 degrees with an arrow head
                let pts: Vec<Pos2> = (0..=14).map(|k| { let t = 0.6 + k as f32 * 0.32; c + Vec2::new(t.cos(), -t.sin()) * 3.2 }).collect();
                painter.add(egui::Shape::line(pts.clone(), acc));
                if let (Some(&e), Some(&p)) = (pts.last(), pts.get(pts.len() - 2)) {
                    let dir = (e - p).normalized();
                    let n = Vec2::new(-dir.y, dir.x);
                    painter.add(egui::Shape::convex_polygon(vec![e + dir * 2.6, e - dir * 0.6 + n * 2.2, e - dir * 0.6 - n * 2.2], th.accent, Stroke::NONE));
                }
            }
            let pv = view.w2s(app.canvas.rot_pivot.unwrap_or([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]));
            painter.circle_filled(pv, 5.0, th.view());
            painter.circle_stroke(pv, 5.0, acc);
            painter.line_segment([pv - Vec2::new(8.0, 0.0), pv + Vec2::new(8.0, 0.0)], acc);
            painter.line_segment([pv - Vec2::new(0.0, 8.0), pv + Vec2::new(0.0, 8.0)], acc);
        } else if app.canvas.mode == Mode::Select && sel_info.handles_apply && policy.move_shapes {
            for h in 0..8 {
                let hr = Rect::from_center_size(handle_screen(&view, b, h), Vec2::splat(9.0));
                painter.rect_filled(hr, 2.0, th.view());
                painter.rect_stroke(hr, 2.0, Stroke::new(1.5_f32, th.accent));
            }
        }
    }

    // points of the shape being edited
    if let Some(node_shape) = editing_nodes.and_then(|id| d.loops.iter().find(|l| l.id == id)) {
        let pts = shapes::points(node_shape);
        let hov = hover_w.and_then(|w| node_at(app, &pts, w));
        if let NodeDrag::Box { start } = &app.canvas.node_drag {
            if let Some(cur) = pointer_w {
                let r = Rect::from_two_pos(to_s(*start), to_s(cur));
                painter.rect_filled(r, 0.0, th.accent.gamma_multiply(0.12));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, th.accent));
            }
        }
        // where a click would add a point
        if hov.is_none() && matches!(app.canvas.node_drag, NodeDrag::None) {
            if let Some(w) = hover_w {
                let mut probe = node_shape.clone();
                if let Some(i) = shapes::insert_point(&mut probe, w, tol) { let q = shapes::points(&probe)[i]; painter.circle(to_s(q), 4.5, th.accent.gamma_multiply(0.35), Stroke::new(1.0_f32, th.accent)); }
            }
        }
        // very dense shapes (a flattened circle): small dots instead of handles that would merge into a blob
        let per: f32 = pts.windows(2).map(|w| to_s(w[0]).distance(to_s(w[1]))).sum();
        let dense = per / (pts.len().max(1) as f32) < 8.0;
        for (k, p) in pts.iter().enumerate() {
            let s = to_s(*p);
            let (sel, hot) = (app.canvas.node_sel.contains(&k), hov == Some(k));
            if dense && !sel && !hot { painter.circle_filled(s, 1.6, th.accent); continue; }
            let r = Rect::from_center_size(s, Vec2::splat(if hot { 9.0 } else { 7.0 }));
            painter.rect_filled(r, 1.5, if sel { th.accent } else { Color32::WHITE });
            painter.rect_stroke(r, 1.5, Stroke::new(1.5_f32, th.accent));
        }
    }

    // holding tabs (automatic and manual)
    {
        let hov_tab = editing_tabs.and_then(|id| hover_w.and_then(|w| hovered_tab(app, id, w)));
        for (k, o) in d.ops.iter().enumerate() {
            if !o.p.tabs || !matches!(o.p.kind, putiacnc_core::opkind::OpKind::Outside | putiacnc_core::opkind::OpKind::Inside | putiacnc_core::opkind::OpKind::Online) { continue; }
            // manual tabs follow their shapes; automatic ones sit where the generated toolpath really leaves them (an estimate while it is
            // being regenerated); the copies of live arrays have theirs too, each on its own copy
            let marks: Option<Vec<[f64; 2]>> = app.tp.state.output.as_ref().filter(|_| !app.gen_stale())
                .map(|out| out.tab_marks.iter().filter(|m| m.op == k).map(|m| m.mid).collect());
            let items = putiacnc_core::arrays::tab_spots(d, k, marks.as_deref());
            let editing = editing_tabs == Some(o.id);
            let col = op_color(k, dark);
            let half = o.p.tab_w.unwrap_or(5.0) / 2.0;
            // the operation's own tabs, then (manual tabs only) those its Parts hold, on every instance
            let mut marks: Vec<(crate::app::TabRef, Option<TabSpot>)> = items.into_iter().enumerate().map(|(i, it)| (crate::app::TabRef::Own(i), it)).collect();
            if o.p.tab_pts.is_some() { marks.extend(tabs::part_tab_marks(d, o.id).into_iter().map(|(r, q, t)| (r, Some((q, t))))); }
            for (tref, item) in marks.iter() {
                let Some((t, tang)) = item else { continue };
                let (a, b) = (to_s([t[0] - tang[0] * half, t[1] - tang[1] * half]), to_s([t[0] + tang[0] * half, t[1] + tang[1] * half]));
                let hot = editing && hov_tab == Some(*tref);
                painter.line_segment([a, b], Stroke::new(if editing { 10.0_f32 } else { 9.0 }, Color32::WHITE.gamma_multiply(0.95)));
                painter.line_segment([a, b], Stroke::new(if editing { 6.0_f32 } else { 5.5 }, if hot { th.accent } else { col }));
                if editing { painter.circle(to_s(*t), 4.0, Color32::WHITE, Stroke::new(1.5_f32, if hot { th.accent } else { col })); }
            }
        }
        if let (Some(id), Some(w)) = (editing_tabs, hover_w) {
            if hov_tab.is_none() && app.canvas.tab_drag.is_none() {
                if let Some((_, q, dist, tang)) = nearest_outline(app, id, w) {
                    if dist * app.canvas.scale as f64 <= TAB_REACH_PX {
                        let half = d.ops.iter().find(|o| o.id == id).and_then(|o| o.p.tab_w).unwrap_or(5.0) / 2.0;
                        let (a, b) = (to_s([q[0] - tang[0] * half, q[1] - tang[1] * half]), to_s([q[0] + tang[0] * half, q[1] + tang[1] * half]));
                        painter.line_segment([a, b], Stroke::new(6.0_f32, th.accent.gamma_multiply(0.45)));
                    }
                }
            }
        }
    }

    if app.canvas.overlays.toolpath {
        // the toolpath on hand stays drawn while a new one is worked out, so it does not blink off with every change; the operations the
        // changes since have made out of date are drawn grey and thin, so they are never taken for the result (the others are still exact)
        let stale = app.stale_ops().unwrap_or_default();
        let opacity = app.ui.prefs.toolpath_opacity.unwrap_or(0.4).clamp(0.1, 1.0);
        let fade = opacity;
        // the operations of the toolpath by id, as they were when it was made (the list may have changed since)
        let made_ops = app.tp.state.out_from.as_ref().map_or(&app.doc.data().ops, |d| &d.ops);
        if let Some(o) = &app.tp.state.output {
            // a pen draws a line as wide as the pen, in its ink colour when it has one: so the 2D view shows what the paper will get
            let pens: Vec<Option<(f64, Option<Color32>)>> = app.doc.data().ops.iter().map(|op| {
                if op.p.kind != putiacnc_core::opkind::OpKind::Draw { return None; }
                app.doc.data().tools.iter().find(|t| t.id == op.p.tool).map(|t| (t.dia, t.ink_rgb().map(|c| Color32::from_rgb(c[0], c[1], c[2]))))
            }).collect();
            let n_ops = made_ops.len().max(pens.len()).max(o.moves.iter().map(|m| m.op + 1).max().unwrap_or(0));
            let stale_stroke = Stroke::new(1.0_f32, th.rapid().gamma_multiply(0.45 * opacity.max(0.6)));
            let mut op_styles: Vec<OpStyle> = Vec::with_capacity(n_ops);
            for op in 0..n_ops {
                if stale.contains(&op) {
                    op_styles.push((stale_stroke, stale_stroke, None));
                    continue;
                }
                let op_fade = if app.canvas.solo_op.is_some_and(|id| made_ops.get(op).is_none_or(|o| o.id != id)) { 0.12 } else { 1.0 };
                let hot = made_ops.get(op).is_some_and(|o| hover_ops.contains(&o.id));
                let f = if hot { 1.0 } else { fade * op_fade };
                let rapid = Stroke::new(if hot { 2.4_f32 } else { 1.0_f32 }, th.rapid().gamma_multiply(f));
                if let Some((dia, ink)) = pens.get(op).copied().flatten() {
                    // opaque, so the joints of a long line do not show as darker beads; rounded ends make the corners meet
                    let c = ink.unwrap_or_else(|| op_color(op, dark)).gamma_multiply(f);
                    let w = (dia as f32 * app.canvas.scale).max(1.0);
                    let cap = (w > 2.5).then_some((w / 2.0, c));
                    op_styles.push((Stroke::new(w, c), rapid, cap));
                } else {
                    let cut = Stroke::new(if hot { 2.4_f32 } else { 1.0_f32 }, op_color(op, dark).gamma_multiply(0.85 * f));
                    op_styles.push((cut, rapid, None));
                }
            }
            draw_toolpath_runs(&painter, &view, app.tp.state.out_ver, 0, &o.moves, [0.0, 0.0], app.canvas.overlays.rapids, &op_styles);
        }
        // the toolpath of each separate piece, in the piece's own frame: drawn where the piece sits in the drawing
        for (pi, pp) in app.tp.state.pieces.iter().enumerate() {
            let Some(pc) = app.doc.data().ops.get(pp.job.op_index).and_then(|o| o.p.piece.as_ref()) else { continue };
            let f = fade * if app.canvas.solo_op.is_some_and(|id| app.doc.data().ops.get(pp.job.op_index).is_none_or(|o| o.id != id)) { 0.12 } else { 1.0 };
            let n_ops = pp.output.moves.iter().map(|m| m.op + 1).max().unwrap_or(0);
            let rapid = Stroke::new(1.0_f32, th.rapid().gamma_multiply(f));
            let op_styles: Vec<OpStyle> = (0..n_ops)
                .map(|op| (Stroke::new(1.0_f32, op_color(op, dark).gamma_multiply(0.85 * f)), rapid, None))
                .collect();
            draw_toolpath_runs(&painter, &view, app.tp.state.out_ver, pi + 1, &pp.output.moves, [pc.x, pc.y], app.canvas.overlays.rapids, &op_styles);
        }
    }

    if app.canvas.overlays.toolpath {crate::cutcues::draw(&painter,&view,app);}
    if app.canvas.overlays.toolpath { updating_badge(&painter, &mut app.tp, &app.doc, rect, th.accent); }
    // Design's drawing warnings, marked where they are (a sign at the first shape concerned)
    if app.ui.step == crate::app::Step::Design {
        let found = app.drawing_findings();
        let mut placed: Vec<Pos2> = Vec::new();
        for f in found.iter().filter(|f| !matches!(f.kind, putiacnc_core::checks::Kind::EmptyOperation | putiacnc_core::checks::Kind::StockExceedsMachine | putiacnc_core::checks::Kind::AllSkipped)) {
            let level = if f.kind == putiacnc_core::checks::Kind::NoOperation { crate::app::Level::Info } else { crate::app::Level::Warning };
            // two findings about the same shape stand side by side
            let mut c = view.w2s([f.at[0], f.at[1]]) + Vec2::new(0.0, -14.0);
            while placed.iter().any(|p| p.distance(c) < 16.0) { c.x += 18.0; }
            placed.push(c);
            if rect.contains(c) { crate::msg::paint_sign(&painter, c, level, crate::msg::colour(level, dark)); }
        }
    }
    // the start marker goes over the handles and the cutting cues: it is what the pointer grabs first there
    crate::startpt::draw(&painter, &view, app, th.accent, resp.hover_pos());

    // previews
    let prev_col = act_idx.map(|k| op_color(k, dark)).unwrap_or(th.accent);
    let mut hud: Option<String> = None;
    if let Drag::Rotate { total, .. } = &app.canvas.drag { hud = Some(format!("{:.1}°", total)); }
    if let Some(e) = &draw_eval {
        let (a, b) = (e.a, e.b);
        let faint = Stroke::new(1.0_f32, prev_col.gamma_multiply(0.4));
        let outline = |l: &putiacnc_core::model::LoopData| {
            let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if let Some(f) = pts.first().copied() { pts.push(f); }
            egui::Shape::line(pts, Stroke::new(2.0_f32, prev_col))
        };
        match e.kind {
            DrawKind::PointGrid | DrawKind::BoltCircle => {
                for c in e.loops.iter().filter_map(point_centre) {
                    let s = to_s(c);
                    let st = Stroke::new(2.0_f32, prev_col);
                    painter.circle_stroke(s, 4.0, st);
                    painter.line_segment([s - Vec2::new(8.0, 0.0), s + Vec2::new(8.0, 0.0)], st);
                    painter.line_segment([s - Vec2::new(0.0, 8.0), s + Vec2::new(0.0, 8.0)], st);
                }
                if e.kind == DrawKind::PointGrid { painter.rect_stroke(Rect::from_two_pos(to_s(a), to_s(b)), 0.0, faint); }
                else { painter.circle_stroke(to_s(a), (b[0] - a[0]).hypot(b[1] - a[1]) as f32 * app.canvas.scale, faint); }
            }
            _ => {
                for l in &e.loops { painter.add(outline(l)); }
                if e.kind == DrawKind::Circle { let s = to_s(a); let st = Stroke::new(1.0_f32, prev_col); painter.line_segment([s - Vec2::new(6.0, 0.0), s + Vec2::new(6.0, 0.0)], st); painter.line_segment([s - Vec2::new(0.0, 6.0), s + Vec2::new(0.0, 6.0)], st); }
            }
        }
        let l = |v: f64| crate::widgets::fmt_len(ui, v);
        hud = Some(match e.hud {
            DrawHud::Holes { n, radius } => format!("{} holes, radius {}", n, l(radius)),
            DrawHud::Grid { n, w, h } => format!("{} holes, {} × {}", n, l(w), l(h)),
            DrawHud::Radius(r) => format!("radius {}", l(r)),
            DrawHud::Diameter(d) => format!("diameter {}", l(d)),
            DrawHud::Size(w, h) => format!("{} × {}", l(w), l(h)),
        });
    }
    if app.tools.text.open {
        for l in &app.tools.text.preview {
            let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if let Some(f) = pts.first().copied() { pts.push(f); }
            painter.add(egui::Shape::line(pts, Stroke::new(2.2_f32, prev_col)));
        }
        if let Some(p) = app.tools.text.pos {
            let c = to_s(p);
            painter.line_segment([c - Vec2::new(6.0, 0.0), c + Vec2::new(6.0, 0.0)], Stroke::new(1.0_f32, prev_col));
            painter.line_segment([c - Vec2::new(0.0, 6.0), c + Vec2::new(0.0, 6.0)], Stroke::new(1.0_f32, prev_col));
        }
    }
    if let Drag::Box { start } = &app.canvas.drag {
        if let Some(cur) = pointer_w {
            let r = Rect::from_two_pos(to_s(*start), to_s(cur));
            let crossing = cur[0] < start[0];
            let color = if crossing { Color32::from_rgb(40, 165, 95) } else { th.accent };
            painter.rect_filled(r, 0.0, color.gamma_multiply(0.15));
            if crossing { painter.add(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(1.0_f32, color), 5.0, 3.0)); }
            else { painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, color)); }
        }
    }
    if let Some(p) = typed_at {
        if let Some(all) = crate::dynin::preview(app, p, zero) {
            for v in all { painter.add(egui::Shape::line(v.iter().map(|q| to_s(*q)).collect(), Stroke::new(2.0_f32, prev_col))); }
        }
    }
    if app.canvas.mode == Mode::Line && !app.canvas.poly.is_empty() {
        let mut pts: Vec<Pos2> = app.canvas.poly.iter().map(|p| to_s(*p)).collect();
        if let (Some(t), Some(&last), true) = (hover_target, app.canvas.poly.last(), app.canvas.dyn_in.is_none()) {
            let c = t.p;
            hud = Some(crate::widgets::fmt_len(ui, (c[0] - last[0]).hypot(c[1] - last[1])));
            pts.push(to_s(c));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(2.0_f32, prev_col)));
        for p in &app.canvas.poly { painter.circle_filled(to_s(*p), 3.0, prev_col); }
    }
    // loose ends of open contours: red where nothing meets them, amber where another end is within the cleanup tolerance
    if app.canvas.overlays.open_ends || app.tools.clean.open {
        let ends = putiacnc_core::cleanup::loose_ends(&app.doc.data().loops, app.tools.clean.tol);
        for (_, _, p, joinable) in ends.into_iter().take(4000) {
            let col = if joinable { Color32::from_rgb(235, 150, 20) } else { Color32::from_rgb(220, 50, 47) };
            painter.circle_stroke(to_s(p), 7.0, Stroke::new(2.0_f32, col));
        }
    }
    // Clean up's Simplify preview: red dots on the points that would go, green on the ones that stay
    if app.tools.clean.open && app.tools.clean.simplify {
        let scope = app.simplify_scope();
        let total: usize = scope.iter().map(|&i| app.doc.data().loops[i].pts.len() / 2).sum();
        if total <= 60_000 {
            let mut after = app.doc.data().loops.clone();
            putiacnc_core::cleanup::simplify(&mut after, &scope, app.tools.clean.simp_tol.max(1e-4));
            for &i in &scope {
                let kept: std::collections::HashSet<(i64, i64)> = after[i].pts.chunks(2).map(|c| (c[0], c[1])).collect();
                for c in app.doc.data().loops[i].pts.chunks(2) {
                    let q = to_s([c[0] as f64 / 1000.0, c[1] as f64 / 1000.0]);
                    if kept.contains(&(c[0], c[1])) { painter.circle_filled(q, 3.0, Color32::from_rgb(40, 160, 90)); }
                    else { painter.circle_filled(q, 2.0, Color32::from_rgb(220, 50, 47)); }
                }
            }
        }
    }
    paint_alignment(ui,app,&painter,&view,keys.free());
    // the snap marker: the object snap point the active gesture or the placing tool actually used in this frame, nothing else
    let marker = app.canvas.snap_hit.get();
    if let Some(m) = marker {
        let c = to_s(m.p);
        let st = Stroke::new(2.0_f32, th.shape_selected());
        match m.kind {
            crate::osnap::Kind::Corner | crate::osnap::Kind::Stock => { painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(11.0)), 0.0, st); }
            crate::osnap::Kind::Midpoint => { painter.add(egui::Shape::closed_line(vec![c + Vec2::new(0.0, -6.0), c + Vec2::new(6.0, 5.0), c + Vec2::new(-6.0, 5.0)], st)); }
            crate::osnap::Kind::Centre => { painter.circle_stroke(c, 6.0, st); painter.circle_filled(c, 1.5, th.shape_selected()); }
            crate::osnap::Kind::Crossing => {
                painter.line_segment([c + Vec2::new(-6.0, -6.0), c + Vec2::new(6.0, 6.0)], st);
                painter.line_segment([c + Vec2::new(-6.0, 6.0), c + Vec2::new(6.0, -6.0)], st);
            }
        }
        painter.text(c + Vec2::new(10.0, 10.0), egui::Align2::LEFT_TOP, m.kind.label(), egui::FontId::proportional(11.0), th.shape_selected());
    }
    if app.canvas.mode == Mode::Measure { paint_measure(app, &painter, &view, hover_target.map(|t| t.p)); }
    if app.canvas.mode == Mode::Trim {
        if let Some(w) = hover_w {
            match trim_hover(app, w, 8.0 / app.canvas.scale as f64) {
                Some(TrimHover::Trim(_, plan)) => {
                    painter.add(egui::Shape::line(plan.remove.iter().map(|q| to_s(*q)).collect(), Stroke::new(4.0_f32, Color32::from_rgb(220, 50, 47))));
                }
                Some(TrimHover::Extend(_, plan)) => {
                    painter.line_segment([to_s(plan.from), to_s(plan.to)], Stroke::new(3.0_f32, Color32::from_rgb(40, 160, 90)));
                    painter.circle_filled(to_s(plan.to), 4.0, Color32::from_rgb(40, 160, 90));
                }
                Some(TrimHover::Nothing) => {
                    let m = if app.canvas.shapes.trim_extend { "nothing to run on to" } else { "nothing crosses here" };
                    painter.text(to_s(w) + Vec2::new(12.0, 14.0), egui::Align2::LEFT_TOP, m, egui::FontId::proportional(12.0), th.hud());
                }
                None => {}
            }
        }
    }
    if let Some(h) = hover_w {
        // the point a tool would use (the end of a drawing drag, the placing tool's point), else the pointer itself
        let target = draw_eval.as_ref().map(|e| e.active.p).or(hover_target.map(|t| t.p));
        let c = target.unwrap_or(h);
        if target.is_some() && marker.is_none() { painter.circle_stroke(to_s(c), 5.0, Stroke::new(1.0_f32, th.shape_selected())); }
        if let Some(t) = hud {
            painter.text(to_s(c) + Vec2::new(12.0, -12.0), egui::Align2::LEFT_BOTTOM, t, egui::FontId::monospace(12.0), th.hud());
        }
        painter.text(rect.right_bottom() + Vec2::new(-10.0, -6.0), egui::Align2::RIGHT_BOTTOM,
            { let (k, d) = (crate::widgets::len_k(ui), if crate::widgets::inches(ui) { 4 } else { 2 }); format!("X {:.*}  Y {:.*} {}", d, (c[0] - zero.0) / k, d, (c[1] - zero.1) / k, crate::widgets::len_unit(ui)) }, egui::FontId::monospace(12.0), th.hud().gamma_multiply(0.6));
    }
    if app.canvas.overlays.axes { draw_axes(&painter, &view, app.canvas.scale, (sw, sh), zero, th.dark, ui); }
    let mut orect = rect;
    if app.canvas.overlays.rulers {
        let sel_bb = app.sel_info().bbox;
        draw_rulers(&painter, rect, &view, app.canvas.scale, zero, hover_w, sel_bb, th.accent, ui);
        orect = Rect::from_min_max(rect.min + Vec2::splat(RULER), rect.max);
    }
    if part_edit_bar(&ctx, app, rect) { app.finish_part_edit(); }
    if !app.ui.win.tools && !app.ui.win.machines {
        let frac = app.canvas.scale / crate::zoomcard::actual_scale(crate::zoomcard::display_dpi(&ctx, app.ui.prefs.display_dpi), ctx.pixels_per_point());
        overlays(&ctx, app, orect, frac);
        rotate_popup(&ctx, app, rect);
        // what the zoom card asked for takes effect on the next frame
        match app.canvas.zoom_act.take() {
            Some(crate::zoomcard::Act::By(f)) => { zoom_centre(&mut app.canvas, rect, f); ctx.request_repaint(); }
            Some(crate::zoomcard::Act::To(t)) => { let f = t / frac.max(1e-6); zoom_centre(&mut app.canvas, rect, f); ctx.request_repaint(); }
            Some(crate::zoomcard::Act::Fit) => { app.canvas.fit_pending = true; ctx.request_repaint(); }
            None => {}
        }
    }
}

/// The bar of the Part editor, over the top of the canvas: "Editing part: Side panel (3 instances)" and *Done* (Esc does the same).
/// True when Done was pressed.
fn part_edit_bar(ctx: &egui::Context, app: &App, rect: Rect) -> bool {
    let Some(title) = app.part_edit_title() else { return false };
    let th = app.ui.theme;
    let mut done = false;
    egui::Area::new(egui::Id::new("part_edit_bar")).order(egui::Order::Foreground).pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(Pos2::new(rect.center().x, rect.top() + 66.0 + app.canvas.palette_extra)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).fill(th.accent.gamma_multiply(0.18)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(title).strong());
                if ui.button(putiacnc_core::i18n::tr("Done")).on_hover_text(putiacnc_core::i18n::tr("Close the part and keep its changes (Esc)")).clicked() { done = true; }
            });
        });
    });
    done
}

/// Where a holding tab is drawn: its point on the outline and the outline's direction there.
type TabSpot = ([f64; 2], [f64; 2]);

#[derive(Clone, PartialEq, Eq)]
struct ShapesMeshKey {
    edit_ver: u64,
    sel_hash: u64,
    sel_len: usize,
    solo_op: Option<i64>,
    act_op: i64,
    hover_op: Option<i64>,
    hover_ops_hash: u64,
    listed_hash: u64,
    editing_nodes: Option<u64>,
    scale_bits: u32,
    ppp_bits: u32,
    dark: bool,
    accent: Color32,
}

#[derive(Clone)]
struct CachedShapesMesh {
    key: ShapesMeshKey,
    base: Pos2,
    mesh: egui::Mesh,
}

fn hash_slice<T: std::hash::Hash>(items: &[T]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    items.len().hash(&mut h);
    for x in items { x.hash(&mut h); }
    h.finish()
}

fn hash_set(set: &std::collections::BTreeSet<u64>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    set.len().hash(&mut h);
    for &x in set { x.hash(&mut h); }
    h.finish()
}

#[allow(clippy::too_many_arguments)] // Per-frame 2D shape mesh cache helper taking view, theme, and hover state
fn draw_shapes_mesh(
    painter: &egui::Painter,
    view: &View,
    app: &App,
    d: &putiacnc_core::model::ProjectData,
    th: &crate::theme::Theme,
    dark: bool,
    hover_op: Option<i64>,
    hover_ops: &[i64],
    listed: &[u64],
    editing_nodes: Option<u64>,
) {
    if d.loops.is_empty() { return; }
    let preview_dimming = !app.canvas.ghost.hide.is_empty() || (app.tools.text.open && app.tools.text.edit.is_some() && !app.tools.text.preview.is_empty());
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let base = view.w2s([0.0, 0.0]);
    let key = ShapesMeshKey {
        edit_ver: app.doc.edit_ver(),
        sel_hash: hash_set(app.doc.selection()),
        sel_len: app.doc.selection().len(),
        solo_op: app.canvas.solo_op,
        act_op: d.act,
        hover_op,
        hover_ops_hash: hash_slice(hover_ops),
        listed_hash: hash_slice(listed),
        editing_nodes,
        scale_bits: view.scale.to_bits(),
        ppp_bits: ppp.to_bits(),
        dark,
        accent: th.accent,
    };
    let cache_id = egui::Id::new("shapes_mesh_cache");
    let build = || {
        let mut tess = egui::epaint::Tessellator::new(
            ppp,
            egui::epaint::TessellationOptions {
                feathering: d.loops.len() <= 1000,
                ..Default::default()
            },
            [1, 1],
            vec![],
        );
        let mut mesh = egui::Mesh::default();
        let preferred = app.canvas.solo_op.unwrap_or(d.act);
        let to_s = |p: [f64; 2]| view.w2s(p);
        for (i, l) in d.loops.iter().enumerate() {
            if d.shape_hidden(l) { continue; }
            let opi = d.ops.iter().position(|o| o.id == preferred && d.op_cuts(o, l))
                .or_else(|| d.ops.iter().position(|o| d.op_cuts(o, l)));
            let selected = app.doc.selection().contains(&l.id);
            let layer_col = if opi.is_none() {
                d.layers.iter().find(|x| x.id == d.layer_of(l)).and_then(|x| x.rgb()).map(|c| Color32::from_rgb(c[0], c[1], c[2]))
            } else { None };
            let col = if selected { th.shape_selected() } else { opi.map(|k| op_color(k, dark)).or(layer_col).unwrap_or(th.shape_idle()) };
            let faded = preview_dimming && app.dimmed_by_preview(i);
            let solo_fade = if app.canvas.solo_op.is_some_and(|id| !d.ops.iter().any(|o| o.id == id && d.op_cuts(o, l))) { 0.12 } else { 1.0 };
            let hot_op = hover_op.and_then(|id| d.ops.iter().position(|o| o.id == id && d.op_cuts(o, l)))
                .or_else(|| d.ops.iter().position(|o| hover_ops.contains(&o.id) && d.op_cuts(o, l)));
            let hot = hot_op.is_some() || listed.contains(&l.id);
            let col = if let Some(k) = hot_op { op_color(k, dark) } else if hot { th.accent } else if faded { col.gamma_multiply(0.3 * solo_fade) } else { col.gamma_multiply(solo_fade) };
            if shapes::is_point(l) {
                if let Some(b) = shapes::bbox(l) {
                    let s = to_s([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
                    let st = Stroke::new(if selected { 2.5_f32 } else { 1.8_f32 }, col);
                    tess.tessellate_circle(egui::epaint::CircleShape::stroke(s, 4.0, st), &mut mesh);
                    tess.tessellate_path(&egui::epaint::PathShape::line(vec![s - Vec2::new(8.0, 0.0), s + Vec2::new(8.0, 0.0)], st), &mut mesh);
                    tess.tessellate_path(&egui::epaint::PathShape::line(vec![s - Vec2::new(0.0, 8.0), s + Vec2::new(0.0, 8.0)], st), &mut mesh);
                }
                continue;
            }
            let mut pts: Vec<Pos2> = l.pts.chunks_exact(2).map(|c| to_s([c[0] as f64 / shapes::S, c[1] as f64 / shapes::S])).collect();
            if l.closed() { if let Some(f) = pts.first().copied() { pts.push(f); } }
            let stroke = Stroke::new(
                if hot { 3.0_f32 } else if faded { 1.2_f32 } else if editing_nodes == Some(l.id) { 3.0_f32 } else if selected { 2.5_f32 } else { 1.8_f32 },
                if editing_nodes == Some(l.id) { th.accent } else { col },
            );
            tess.tessellate_path(&egui::epaint::PathShape::line(pts, stroke), &mut mesh);
        }
        mesh
    };
    if preview_dimming {
        let mesh = build();
        if !mesh.is_empty() { painter.add(egui::Shape::mesh(mesh)); }
        return;
    }
    let cached: std::sync::Arc<CachedShapesMesh> = match ctx.data(|x| x.get_temp::<std::sync::Arc<CachedShapesMesh>>(cache_id)) {
        Some(c) if c.key == key => c,
        _ => {
            let arc = std::sync::Arc::new(CachedShapesMesh { key, base, mesh: build() });
            ctx.data_mut(|x| x.insert_temp(cache_id, std::sync::Arc::clone(&arc)));
            arc
        }
    };
    if cached.mesh.is_empty() { return; }
    let mut mesh = cached.mesh.clone();
    let delta = base - cached.base;
    if delta != Vec2::ZERO { mesh.translate(delta); }
    painter.add(egui::Shape::mesh(mesh));
}

#[derive(Clone, PartialEq, Eq)]
struct ToolpathMeshKey {
    out_ver: u64,
    scale_bits: u32,
    ppp_bits: u32,
    show_rapids: bool,
    styles_hash: u64,
}

#[derive(Clone)]
struct CachedMesh {
    key: ToolpathMeshKey,
    base: Pos2,
    mesh: egui::Mesh,
}

/// Per-operation 2D toolpath style: `(cut_stroke, rapid_stroke, optional_pen_cap)`.
type OpStyle = (Stroke, Stroke, Option<(f32, Color32)>);

fn hash_styles(op_styles: &[OpStyle]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (c, r, cap) in op_styles {
        c.width.to_bits().hash(&mut h);
        c.color.hash(&mut h);
        r.width.to_bits().hash(&mut h);
        r.color.hash(&mut h);
        cap.map(|(w, col)| (w.to_bits(), col)).hash(&mut h);
    }
    h.finish()
}

/// Simplifies a screen-space polyline by dropping intermediate vertices within `tol_px` perpendicular
/// distance of the chord between their neighbours, keeping exact endpoints.
fn simplify_screen_pts(pts: &mut Vec<Pos2>, tol_px: f32) {
    if pts.len() <= 2 { return; }
    let tol2 = tol_px * tol_px;
    let mut write = 1usize;
    for read in 1..pts.len() - 1 {
        let a = pts[write - 1];
        let b = pts[read];
        let c = pts[read + 1];
        let ac = c - a;
        let len2 = ac.length_sq();
        let keep = if len2 < 1e-6 {
            false
        } else {
            let ab = b - a;
            let t = ab.dot(ac) / len2;
            if !(0.0..=1.0).contains(&t) {
                true
            } else {
                let cross = ab.x * ac.y - ab.y * ac.x;
                (cross * cross) > tol2 * len2
            }
        };
        if keep {
            pts[write] = b;
            write += 1;
        }
    }
    // the guard above means `pts` holds at least three points, so its last is the end of the polyline
    if let Some(&end) = pts.last() {
        pts[write] = end;
        pts.truncate(write + 1);
    }
}

/// Draws 2D toolpath moves using a cached, pre-tessellated `egui::Mesh` (Step 3 of Phase 3b):
/// - Coalesces consecutive moves of one style into polylines (`PathShape`),
/// - Merges screen points closer than 0.5 px and drops sub-pixel collinear points,
/// - Tessellates once per `(out_ver, style, zoom, dpi)` and translates the cached mesh on pan.
#[allow(clippy::too_many_arguments)] // Per-frame 2D toolpath mesh cache helper taking view, moves, and styles
fn draw_toolpath_runs(
    painter: &egui::Painter,
    view: &View,
    out_ver: u64,
    part_idx: usize,
    moves: &[putiacnc_core::toolpath::Move],
    shift: [f64; 2],
    show_rapids: bool,
    op_styles: &[OpStyle],
) {
    if moves.is_empty() || op_styles.is_empty() { return; }
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point();
    let key = ToolpathMeshKey {
        out_ver,
        scale_bits: view.scale.to_bits(),
        ppp_bits: ppp.to_bits(),
        show_rapids,
        styles_hash: hash_styles(op_styles),
    };
    let base = view.w2s(shift);
    let cache_id = egui::Id::new(("toolpath_mesh_cache", part_idx));
    let cached: std::sync::Arc<CachedMesh> = match ctx.data(|d| d.get_temp::<std::sync::Arc<CachedMesh>>(cache_id)) {
        Some(c) if c.key == key => c,
        _ => {
            let mut tess = egui::epaint::Tessellator::new(
                ppp,
                egui::epaint::TessellationOptions {
                    feathering: moves.len() <= 20_000,
                    ..Default::default()
                },
                [1, 1],
                vec![],
            );
            let mut mesh = egui::Mesh::default();
            let mut cur_stroke: Option<Stroke> = None;
            let mut pts: Vec<Pos2> = Vec::new();
            let mut last_world: Option<[f64; 2]> = None;
            let mut last_pushed = Pos2::ZERO;
            let mut pending_end: Option<Pos2> = None;
            // On very dense multi-pass toolpaths (>20k moves), skip exact XY-duplicate polylines
            // (e.g. repeated Z passes at identical screen coordinates) so cached meshes stay compact.
            let dedup_passes = moves.len() > 20_000;
            let mut seen_runs: std::collections::HashSet<u64> = Default::default();

            let mut flush = |tess: &mut egui::epaint::Tessellator,
                             mesh: &mut egui::Mesh,
                             cur_stroke: &mut Option<Stroke>,
                             pts: &mut Vec<Pos2>,
                             pending_end: &mut Option<Pos2>,
                             last_world: &mut Option<[f64; 2]>| {
                if let Some(end) = pending_end.take() {
                    if pts.len() == 1 || (pts.last().is_some_and(|p| p.distance_sq(end) > 1e-4)) {
                        pts.push(end);
                    }
                }
                if let Some(stroke) = cur_stroke.take() {
                    if pts.len() >= 2 {
                        simplify_screen_pts(pts, 0.25);
                        let draw = if dedup_passes {
                            use std::hash::{Hash, Hasher};
                            let mut h = std::collections::hash_map::DefaultHasher::new();
                            stroke.width.to_bits().hash(&mut h);
                            stroke.color.hash(&mut h);
                            pts.len().hash(&mut h);
                            for p in pts.iter() {
                                ((p.x * 4.0).round() as i32).hash(&mut h);
                                ((p.y * 4.0).round() as i32).hash(&mut h);
                            }
                            seen_runs.insert(h.finish())
                        } else {
                            true
                        };
                        if draw {
                            let path = egui::epaint::PathShape::line(std::mem::take(pts), stroke);
                            tess.tessellate_path(&path, mesh);
                        } else {
                            pts.clear();
                        }
                    } else {
                        pts.clear();
                    }
                } else {
                    pts.clear();
                }
                *last_world = None;
            };

            for m in moves {
                if !m.cut && !show_rapids {
                    if cur_stroke.is_some() { flush(&mut tess, &mut mesh, &mut cur_stroke, &mut pts, &mut pending_end, &mut last_world); }
                    continue;
                }
                if m.from[0] == m.to[0] && m.from[1] == m.to[1] {
                    if dedup_passes && cur_stroke.is_some() {
                        flush(&mut tess, &mut mesh, &mut cur_stroke, &mut pts, &mut pending_end, &mut last_world);
                    }
                    continue;
                }
                let Some(&(cut_stroke, rapid_stroke, pen_cap)) = op_styles.get(m.op) else { continue };
                let stroke = if m.cut { cut_stroke } else { rapid_stroke };
                let b = view.w2s([m.to[0] + shift[0], m.to[1] + shift[1]]);
                let contiguous = cur_stroke == Some(stroke)
                    && last_world.is_some_and(|w| (w[0] - m.from[0]).abs() <= 1e-6 && (w[1] - m.from[1]).abs() <= 1e-6);
                if !contiguous {
                    if cur_stroke.is_some() { flush(&mut tess, &mut mesh, &mut cur_stroke, &mut pts, &mut pending_end, &mut last_world); }
                    let a = view.w2s([m.from[0] + shift[0], m.from[1] + shift[1]]);
                    cur_stroke = Some(stroke);
                    pts.push(a);
                    last_pushed = a;
                }
                // Merge intermediate points closer than 0.5 px in screen space (`0.5^2 = 0.25`).
                if last_pushed.distance_sq(b) >= 0.25 {
                    pts.push(b);
                    last_pushed = b;
                    pending_end = None;
                } else {
                    pending_end = Some(b);
                }
                last_world = Some([m.to[0], m.to[1]]);
                if m.cut {
                    if let Some((r, c)) = pen_cap {
                        tess.tessellate_circle(egui::epaint::CircleShape::filled(b, r, c), &mut mesh);
                    }
                }
            }
            if cur_stroke.is_some() { flush(&mut tess, &mut mesh, &mut cur_stroke, &mut pts, &mut pending_end, &mut last_world); }
            let arc = std::sync::Arc::new(CachedMesh { key, base, mesh });
            ctx.data_mut(|d| d.insert_temp(cache_id, std::sync::Arc::clone(&arc)));
            arc
        }
    };
    if cached.mesh.is_empty() { return; }
    let mut mesh = cached.mesh.clone();
    let delta = base - cached.base;
    if delta != Vec2::ZERO { mesh.translate(delta); }
    painter.add(egui::Shape::mesh(mesh));
}

/// While a new toolpath is worked out after an edit, a badge at the bottom right of the drawing says which operations are updating: their
/// previous paths are drawn grey meanwhile. It shows after a quarter of a second, so a quick update does not flash it.
fn updating_badge(painter: &egui::Painter, tp: &mut Toolpaths, doc: &Document, rect: Rect, accent: Color32) {
    // paused in Design: nothing is updating
    if tp.jobs.gen_job.is_none() { return; }
    let key = egui::Id::new("stale_since");
    let ctx = painter.ctx();
    let stale = tp.stale_ops(doc).filter(|s| !s.is_empty());
    let Some(stale) = stale else { ctx.data_mut(|d| d.remove::<f64>(key)); return };
    let now = ctx.input(|i| i.time);
    let since: f64 = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
    // On-screen updating badge spinner animation and 250 ms reveal delay.
    ctx.request_repaint_after(std::time::Duration::from_millis(100));
    if now - since < 0.25 { return; }
    let names: Vec<String> = stale.iter().filter_map(|&k| tp.state.out_from.as_ref().and_then(|d| d.ops.get(k))).map(putiacnc_core::objects::operation_name).collect();
    let text = if names.len() == 1 { putiacnc_core::i18n::tr_f("Updating toolpath: {op} (grey until it is ready)", &[("op", &names[0])]) }
        else { putiacnc_core::i18n::tr_nf(names.len() as u64, "Updating toolpath: {n} operation (grey until it is ready)", "Updating toolpath: {n} operations (grey until they are ready)", &[]) };
    let dots = ["◐", "◓", "◑", "◒"][((now * 6.0) as usize) % 4];
    let g = painter.layout_no_wrap(format!("{dots}  {text}"), egui::FontId::proportional(12.0), accent);
    // bottom right, above the pointer readout: clear of the palette, the zoom card and the selection bar
    let at = egui::pos2(rect.right() - g.size().x - 18.0, rect.bottom() - g.size().y - 64.0);
    let r = Rect::from_min_size(at, g.size()).expand2(Vec2::new(8.0, 5.0));
    painter.rect(r, 6.0, ctx.style().visuals.window_fill, Stroke::new(1.0_f32, accent.gamma_multiply(0.6)));
    painter.galley(at, g, accent);
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    struct Rig { app: App, ctx: egui::Context, t: f64 }
    impl Rig {
        fn new() -> Self {
            let mut app = App::new(None);
            app.edit(None, |d| d.loops.clear()); app.canvas.snap.snap_on = false; app.canvas.snap.osnap_on = false;
            app.canvas.fit_pending = false; app.canvas.view_touched = true; app.canvas.scale = 2.0; app.canvas.offset = Vec2::new(0.0,700.0);
            Self { app, ctx:egui::Context::default(), t:0.0 }
        }
        fn frame(&mut self, events:Vec<egui::Event>, modifiers:Modifiers) {
            self.t += 0.1;
            let _ = self.ctx.run(egui::RawInput { screen_rect:Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0,800.0))), time:Some(self.t), events, modifiers, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| canvas(ui, &mut self.app));
            });
        }
        fn drag(&mut self, start:Pos2, end:Pos2, modifiers:Modifiers) {
            self.frame(vec![], modifiers);
            self.frame(vec![egui::Event::PointerMoved(start)], modifiers);
            self.frame(vec![egui::Event::PointerButton {pos:start,button:PointerButton::Primary,pressed:true,modifiers}],modifiers);
            self.frame(vec![egui::Event::PointerMoved(start + (end-start)*0.5)],modifiers);
            self.frame(vec![egui::Event::PointerMoved(end)],modifiers);
            self.frame(vec![egui::Event::PointerButton {pos:end,button:PointerButton::Primary,pressed:false,modifiers}],Modifiers::NONE);
        }
    }
    #[test]
    fn operations_picks_without_moving_until_arrange_is_on() {
        let mut r = Rig::new();
        r.app.edit(None, |d| d.loops = vec![shapes::new_rect([150.0,150.0],[250.0,250.0],0.0,0)]);
        let id = r.app.doc.data().loops[0].id;
        let bb = |r: &Rig| shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        let before = bb(&r);
        // the left edge (world x 150, y 200) is at screen (308, 308)
        let (a, b) = (Pos2::new(308.0,308.0), Pos2::new(368.0,308.0));
        r.app.ui.step = crate::app::Step::Operations;
        r.app.canvas.mode = Mode::Rect;
        r.drag(a, b, Modifiers::NONE);
        assert_eq!(r.app.canvas.mode, Mode::Select, "no drawing tool in Operations");
        assert_eq!(r.app.doc.data().loops.len(), 1, "nothing drawn");
        assert!(r.app.doc.selection().contains(&id), "the press selected the shape");
        assert_eq!(bb(&r), before, "and moved nothing");
        // a handle of the selection does not resize it either
        r.drag(Pos2::new(308.0,208.0), Pos2::new(280.0,180.0), Modifiers::NONE);
        assert_eq!(bb(&r), before, "no handles in Operations");
        r.app.ui.arrange = true;
        r.drag(a, b, Modifiers::NONE);
        assert!((bb(&r)[0] - before[0] - 30.0).abs() < 0.01, "Arrange moves it: {:?}", bb(&r));
        r.app.ui.step = crate::app::Step::Design;
        r.app.ui.arrange = false;
        r.drag(b, a, Modifiers::NONE);
        assert!((bb(&r)[0] - before[0]).abs() < 0.01, "Design moves it: {:?}", bb(&r));
    }
    #[test]
    fn shift_drags_in_a_straight_line_and_alt_or_ctrl_drags_off_the_grid() {
        let mut r = Rig::new();
        r.app.canvas.snap.snap_on = true; r.app.canvas.snap.snap_mm = 1.0;
        r.app.edit(None, |d| d.loops = vec![shapes::new_rect([150.0,150.0],[250.0,250.0],0.0,0)]);
        let bb = |r: &Rig| shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        // 2 px per mm: world (x, y) is at screen (2x + 8, 708 - 2y). The left edge is grabbed at y 180, clear of its middle handle.
        let at = |x: f64, y: f64| Pos2::new((2.0 * x + 8.0) as f32, (708.0 - 2.0 * y) as f32);
        r.drag(at(150.0, 180.0), at(180.0, 169.0), Modifiers::SHIFT);
        let b = bb(&r);
        assert!((b[0] - 180.0).abs() < 1e-6 && (b[1] - 150.0).abs() < 1e-6 && (b[2] - b[0] - 100.0).abs() < 1e-6, "Shift keeps it level: {b:?}");
        // without a key the same drag moves it down as well
        r.drag(at(180.0, 180.0), at(210.0, 169.0), Modifiers::NONE);
        let b = bb(&r);
        assert!((b[0] - 210.0).abs() < 1e-6 && (b[1] - 139.0).abs() < 1e-6, "{b:?}");
        // 10.4 mm: the grid rounds the 0.4 mm away, Alt and Ctrl keep it
        for (m, from, want) in [(Modifiers::NONE, 210.0, 220.0), (Modifiers::ALT, 220.0, 230.4), (Modifiers::COMMAND, 230.4, 240.8)] {
            r.drag(at(from, 170.0), at(from + 10.4, 170.0), m);
            assert!((bb(&r)[0] - want).abs() < 1e-3, "{m:?}: {:?}", bb(&r));
        }
    }
    #[test]
    fn the_hint_line_names_the_drag_keys_while_the_selection_moves() {
        let mut r = Rig::new();
        r.app.edit(None, |d| d.loops = vec![shapes::new_rect([150.0,150.0],[250.0,250.0],0.0,0)]);
        let hint = "Shift: only horizontal, vertical or 45° \u{b7} Alt or Ctrl: no snapping";
        let shown = |r: &mut Rig| {
            r.t += 0.1;
            let out = r.ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0,800.0))), time: Some(r.t), ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| canvas(ui, &mut r.app));
            });
            out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == hint))
        };
        r.app.ui.show_hints = false;
        assert!(!shown(&mut r));
        // mid-drag (pressed and moved, not released), even with the navigation hints turned off
        let (a, b) = (Pos2::new(308.0,348.0), Pos2::new(368.0,348.0));
        r.frame(vec![egui::Event::PointerMoved(a)], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerButton { pos: a, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerMoved(b)], Modifiers::NONE);
        assert!(matches!(r.app.canvas.drag, Drag::Move { .. }));
        assert!(shown(&mut r));
    }
    #[test]
    fn drawing_with_alt_and_shift_commits_a_centred_circle_even_if_keys_are_released_at_mouse_up() {
        let mut r = Rig::new(); r.app.canvas.mode = Mode::Ellipse; r.app.canvas.shapes.circle_mode = false;
        r.drag(Pos2::new(400.0,400.0),Pos2::new(460.0,440.0),Modifiers::ALT | Modifiers::SHIFT);
        assert_eq!(r.app.doc.data().loops.len(),1);
        let b = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert!((b[2]-b[0]-(b[3]-b[1])).abs()<0.01);
        assert!(((b[0]+b[2])/2.0 - 196.0).abs()<0.01, "{b:?}");
        assert!(((b[1]+b[3])/2.0 - 154.0).abs()<0.01, "{b:?}");
    }
    #[test]
    fn modified_clicks_cycle_overlaps_even_when_they_are_double_clicks() {
        for modifier in [Modifiers::ALT,Modifiers::CTRL] {
            let mut r=Rig::new();
            let shape=shapes::new_rect([150.0,150.0],[250.0,250.0],0.0,0);
            r.app.edit(None,|d|d.loops=vec![shape.clone(),shape]);
            let (id0, id1) = (r.app.doc.data().loops[0].id, r.app.doc.data().loops[1].id);
            let p=Pos2::new(308.0,408.0);
            r.frame(vec![],modifier);
            for expected in [id1, id0, id1] {
                r.frame(vec![egui::Event::PointerMoved(p)],modifier);
                r.frame(vec![egui::Event::PointerButton{pos:p,button:PointerButton::Primary,pressed:true,modifiers:modifier}],modifier);
                r.frame(vec![egui::Event::PointerButton{pos:p,button:PointerButton::Primary,pressed:false,modifiers:modifier}],Modifiers::NONE);
                assert_eq!(*r.app.doc.selection(),[expected].into_iter().collect::<std::collections::BTreeSet<u64>>());
                assert!(r.app.canvas.node_edit.is_none(),"Modified double-click must keep selecting instead of editing nodes");
            }
        }
    }
    #[test]
    fn box_direction_changes_selection_and_a_duplicate_can_be_dragged() {
        let mut r = Rig::new();
        r.app.edit(None, |d| d.loops = vec![shapes::new_rect([150.0,150.0],[250.0,250.0],0.0,0)]);
        let id0 = r.app.doc.data().loops[0].id;
        r.drag(Pos2::new(250.0,380.0),Pos2::new(380.0,480.0),Modifiers::NONE);
        assert!(r.app.doc.selection().is_empty());
        r.drag(Pos2::new(380.0,480.0),Pos2::new(250.0,380.0),Modifiers::NONE);
        assert_eq!(*r.app.doc.selection(), [id0].into_iter().collect::<std::collections::BTreeSet<u64>>());
        r.app.duplicate_selection();
        let id1 = r.app.doc.data().loops[1].id;
        assert_ne!(id0, id1);
        r.drag(Pos2::new(308.0,308.0),Pos2::new(328.0,328.0),Modifiers::NONE);
        assert_eq!(*r.app.doc.selection(), [id1].into_iter().collect::<std::collections::BTreeSet<u64>>());
        assert_eq!(shapes::bbox(&r.app.doc.data().loops[0]).unwrap(),[150.0,150.0,250.0,250.0]);
        assert_ne!(r.app.doc.data().loops[0].pts,r.app.doc.data().loops[1].pts);
    }

    #[test]
    fn multi_frame_drag_move_is_one_undo_step_and_marks_toolpath_stale() {
        let mut r = Rig::new();
        r.app.edit(None, |d| d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]);
        let before = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        let ver_before = r.app.doc.edit_ver();
        let undo_before = r.app.doc.history().undo.len();
        let at = |x: f64, y: f64| Pos2::new((2.0 * x + 8.0) as f32, (708.0 - 2.0 * y) as f32);
        // Multi-frame drag across 4 intermediate pointer positions must coalesce into one undo step
        r.frame(vec![], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerMoved(at(150.0, 180.0))], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerButton { pos: at(150.0, 180.0), button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }], Modifiers::NONE);
        for x in [160.0, 175.0, 190.0, 200.0] {
            r.frame(vec![egui::Event::PointerMoved(at(x, 180.0))], Modifiers::NONE);
        }
        r.frame(vec![egui::Event::PointerButton { pos: at(200.0, 180.0), button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }], Modifiers::NONE);
        r.app.doc.end_continuous();
        let moved = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert!((moved[0] - (before[0] + 50.0)).abs() < 1e-3, "expected +50mm move: {moved:?}");
        assert!(r.app.doc.edit_ver() > ver_before, "edit version must advance");
        assert!(r.app.gen_stale(), "toolpath must be marked stale after drag");
        assert_eq!(r.app.doc.history().undo.len(), undo_before + 1, "multi-frame drag must produce exactly one undo step");
        r.app.do_undo();
        let restored = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert_eq!(restored, before, "single undo must restore exact pre-drag bbox");
    }

    #[test]
    fn escape_cancels_draw_drag_without_adding_shape_or_undo_step() {
        let mut r = Rig::new();
        r.app.canvas.mode = Mode::Rect;
        let undo_before = r.app.doc.history().undo.len();
        let start = Pos2::new(300.0, 400.0);
        let mid = Pos2::new(380.0, 320.0);
        r.frame(vec![egui::Event::PointerMoved(start)], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerButton { pos: start, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }], Modifiers::NONE);
        r.frame(vec![egui::Event::PointerMoved(mid)], Modifiers::NONE);
        assert!(matches!(r.app.canvas.drag, Drag::Draw { .. }), "draw drag should be active");
        // Pressing Escape clears the active drag before mouse release
        r.frame(vec![egui::Event::Key { key: Key::Escape, physical_key: Some(Key::Escape), pressed: true, repeat: false, modifiers: Modifiers::NONE }], Modifiers::NONE);
        handle_keys(&r.ctx, &mut r.app);
        assert!(matches!(r.app.canvas.drag, Drag::None), "Escape must cancel active drag");
        r.frame(vec![egui::Event::PointerButton { pos: mid, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }], Modifiers::NONE);
        assert!(r.app.doc.data().loops.is_empty(), "cancelled draw must add no shape");
        assert_eq!(r.app.doc.history().undo.len(), undo_before, "cancelled draw must add no undo entry");
    }
}
