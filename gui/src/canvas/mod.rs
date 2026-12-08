//! The 2D drawing canvas: view control, drawing tools, selection and keyboard shortcuts.
use crate::app::{App, Drag, Mode, NodeDrag, View};
use crate::icons::{icon_button, Icon};
use eframe::egui::{
    self, Color32, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};
use putiacnc_core::shapes;
mod backdrop;
mod draw;
mod handles;
mod measure;
mod nodes;
mod palette;
mod rulers;
mod snap;
#[cfg(test)]
mod snap_tests;
#[cfg(test)]
pub(crate) fn rulers_tick_step(scale: f32, k: f64) -> (f64, usize) {
    rulers::tick_step(scale, k)
}
mod interact;
mod render;
mod tabs;
mod trim;
use self::handles::*;
use self::interact::CanvasFrame;
use self::nodes::*;
use self::palette::*;
use self::render::{part_edit_bar, sync_textures, RenderPrep};
use self::rulers::*;
use self::snap::*;
use self::tabs::*;

pub(super) fn finish_poly(app: &mut App, close: bool) {
    let op = 0;
    let pts = std::mem::take(&mut app.canvas.poly);
    if let Some(l) = shapes::new_poly(&pts, close, op) {
        app.add_loop(l);
    }
}

pub fn handle_keys(ctx: &egui::Context, app: &mut App) {
    // a right-click on the drawing counts as Esc: it is fed in as the key, so every place that listens for Esc answers it
    if std::mem::take(&mut app.ui.esc_request) {
        ctx.input_mut(|i| {
            i.events.push(egui::Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
        });
    }
    if ctx.wants_keyboard_input() || crate::widgets::numeric_escape(ctx) {
        return;
    }
    // the shortcuts of the action list (`app::actions`, run by `App::action_keyboard`) are taken before this; what is left here
    // are the keys that mean something only inside a mode or a drag: Esc, Enter and C while drawing a line, the arrows
    // while tabs are being placed the other shortcuts (and Del) are off; Esc ends the mode
    if app.canvas.tab_edit.is_some() {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            app.canvas.tab_edit = None;
        }
        return;
    }
    if app.canvas.node_edit.is_some() {
        node_keys(ctx, app);
        return;
    }
    let (esc, enter, c, up, down, left, right, shift) = ctx.input(|i| {
        let free = !i.modifiers.command && !i.modifiers.alt;
        (
            i.key_pressed(Key::Escape),
            i.key_pressed(Key::Enter),
            free && i.key_pressed(Key::C),
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::ArrowLeft),
            i.key_pressed(Key::ArrowRight),
            i.modifiers.shift,
        )
    });
    if app.canvas.mode == Mode::Line && !app.canvas.poly.is_empty() {
        if enter {
            finish_poly(app, false);
        } else if c {
            finish_poly(app, true);
        }
    }
    if esc {
        // an open tool dialog (fillet, offset, array, combine, clean up) is closed first; the selection stays for the next press
        if app.tools.corners.open
            || app.tools.offset.open
            || app.tools.combine.open
            || app.tools.array.open
            || app.tools.clean.open
        {
            app.tools.corners.open = false;
            app.tools.offset.open = false;
            app.tools.combine.open = false;
            app.tools.array.open = false;
            app.tools.clean.open = false;
        } else if !app.canvas.poly.is_empty() {
            app.canvas.poly.clear();
        } else if !app.canvas.measure.is_empty() {
            app.canvas.measure.clear();
        } else if !matches!(app.canvas.drag, Drag::None) {
            app.canvas.drag = Drag::None;
        } else if app.canvas.rotate_mode {
            app.canvas.rotate_mode = false;
            app.canvas.rot_pivot = None;
        }
        // leaves rotate handles, keeps the selection
        else if !app.doc.selection().is_empty() || !app.ui.op_sel.is_empty() {
            app.doc.sel_mut().clear();
            app.ui.op_sel.clear();
        } else if app.part_editing() && app.canvas.mode == Mode::Select {
            app.finish_part_edit();
        }
        // Esc with nothing left to cancel: Done
        else {
            app.canvas.mode = Mode::Select;
        }
    }
    let step = if app.canvas.snap.snap_on {
        app.canvas.snap.snap_mm
    } else {
        1.0
    } * if shift { 10.0 } else { 1.0 };
    let (dx, dy) = (
        (right as i32 - left as i32) as f64 * step,
        (up as i32 - down as i32) as f64 * step,
    );
    if (dx != 0.0 || dy != 0.0) && app.ui.canvas_policy().move_shapes {
        app.nudge(dx, dy);
    }
}

/// The clamp under `w`, unless a drawing shape is there (shapes win: their edge, or the inside of a selected one).
pub(super) fn clamp_at(app: &App, w: [f64; 2], tol: f64) -> Option<usize> {
    let d = app.doc.data();
    let on_shape = d.loops.iter().any(|l| shapes::dist_to_loop(l, w) <= tol)
        || d.loops
            .iter()
            .any(|l| app.doc.selection().contains(&l.id) && shapes::point_in_loop(l, w));
    if on_shape {
        return None;
    }
    if !app.canvas.overlays.clamps {
        return None;
    }
    d.clamps
        .iter()
        .rposition(|c| w[0] >= c.x && w[0] <= c.x + c.w && w[1] >= c.y && w[1] <= c.y + c.h)
}

/// The scale and offset that frame the stock, plus the machine work area when it is shown, in `rect` (the free band between the
/// palette at the top and the hint at the bottom). Fit is independent of the actual-size zoom percentage.
pub(super) fn fit_view(app: &App, rect: Rect) -> (f32, Vec2) {
    let (sw, sh) = (app.doc.data().stock.w, app.doc.data().stock.h);
    let (mut bw, mut bh) = (sw, sh);
    if app.canvas.overlays.machine_area {
        if let Some(m) = &app.doc.data().machine {
            bw = bw.max(m.x);
            bh = bh.max(m.y);
        }
    }
    // the palette floats over the top of the canvas and the hint over the bottom: frame the stock in the free band between them
    let (top, bottom) = (62.0 + app.canvas.palette_extra, 50.0);
    let avail = rect.height() - top - bottom;
    let (band, top) = if avail >= rect.height() * 0.4 {
        (avail, top)
    } else {
        (rect.height(), 0.0)
    };
    let sx = rect.width() / (bw as f32 * 1.12);
    let sy = band / (bh as f32 * 1.12);
    let scale = sx.min(sy).max(0.01);
    (
        scale,
        Vec2::new(
            rect.width() / 2.0 - bw as f32 * scale / 2.0,
            top + band / 2.0 + bh as f32 * scale / 2.0,
        ),
    )
}

/// Zoom the drawing by `f` about the middle of the canvas (the buttons and keys; the wheel and pinch zoom about the pointer).
pub(super) fn zoom_centre(canvas: &mut crate::app::CanvasState, rect: Rect, f: f32) {
    let (s, o) = crate::zoomcard::zoom_about(
        canvas.scale,
        canvas.offset,
        rect.size() / 2.0,
        f,
        0.05,
        500.0,
    );
    canvas.scale = s;
    canvas.offset = o;
    canvas.view_touched = true;
}

impl App {
    /// Pick a drawing tool, as the palette buttons, the Draw menu, the command palette and the tool keys do (a drag in progress
    /// is dropped).
    pub fn choose_tool(&mut self, m: Mode) {
        self.canvas.drag = Drag::None;
        set_mode(self, m);
    }
}

pub use self::backdrop::scale_dialog;
pub fn canvas(ui: &mut Ui, app: &mut App) {
    let ctx = ui.ctx().clone();
    // the step's rules: Operations draws nothing and moves nothing unless Arrange is on
    let policy = app.ui.canvas_policy();
    if !policy.draw && !matches!(app.canvas.mode, Mode::Select | Mode::Measure) {
        app.choose_tool(Mode::Select);
    }
    if !policy.edit_points && app.canvas.node_edit.is_some() {
        app.canvas.node_edit = None;
        app.canvas.node_drag = NodeDrag::None;
    }
    if !policy.tabs && app.canvas.tab_edit.is_some() {
        app.canvas.tab_edit = None;
    }
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = resp.rect;
    let (sw, sh) = (app.doc.data().stock.w, app.doc.data().stock.h);
    let zero = app.doc.data().stock.work_zero_xy();

    // the tool palette wrapped to another row (or back): frame the stock again below it, unless the view was moved by hand
    if !app.canvas.view_touched && (app.canvas.palette_extra - app.canvas.fit_extra).abs() > 0.5 {
        app.canvas.fit_pending = true;
    }
    // beside the 3D view, the keys go to whichever the pointer is over
    let mine = !app.pointer_in_3d(&ctx);
    let key_act = if mine {
        crate::zoomcard::keys(&ctx)
    } else {
        None
    };
    if app.canvas.fit_pending
        || key_act == Some(crate::zoomcard::Act::Fit)
        || (mine && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::F)))
    {
        let (scale, offset) = fit_view(app, rect);
        app.canvas.scale = scale;
        app.canvas.offset = offset;
        app.canvas.fit_pending = false;
        app.canvas.fit_extra = app.canvas.palette_extra;
        app.canvas.view_touched = false;
    }
    if let Some(crate::zoomcard::Act::By(f)) = key_act {
        zoom_centre(&mut app.canvas, rect, f);
    }
    if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
        app.canvas.offset += resp.drag_delta();
        app.canvas.view_touched = true;
    }
    // the closed hand from the moment the button goes down, so the pan is easy to find and to recognise
    if (resp.hovered() || resp.dragged())
        && ctx.input(|i| {
            i.pointer.button_down(PointerButton::Secondary)
                || i.pointer.button_down(PointerButton::Middle)
        })
    {
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if resp.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let ns = (app.canvas.scale * (scroll * 0.0015).exp()).clamp(0.05, 500.0);
            if let Some(m) = resp.hover_pos() {
                let local = m - rect.min;
                app.canvas.offset = local - (local - app.canvas.offset) * (ns / app.canvas.scale);
            }
            app.canvas.scale = ns;
            app.canvas.view_touched = true;
        }
        // a pinch on a trackpad, or Ctrl and the wheel
        let pinch = crate::zoomcard::pinch(&ctx);
        if (pinch - 1.0).abs() > 1e-4 {
            if let Some(m) = resp.hover_pos() {
                let (ns, no) = crate::zoomcard::zoom_about(
                    app.canvas.scale,
                    app.canvas.offset,
                    m - rect.min,
                    pinch,
                    0.05,
                    500.0,
                );
                app.canvas.scale = ns;
                app.canvas.offset = no;
                app.canvas.view_touched = true;
            }
        }
    }
    // the rotate handles belong to one selection; a different selection ends them (Esc is handled with the other keys)
    if app.doc.selection() != &app.canvas.rot_sel {
        app.canvas.rotate_mode = false;
        app.canvas.rot_pivot = None;
        app.canvas.rot_sel = app.doc.selection().clone();
    }
    if app.canvas.mode != Mode::Select {
        app.canvas.rotate_mode = false;
    }
    let view = View {
        scale: app.canvas.scale,
        offset: app.canvas.offset,
        origin: rect.min,
    };
    let hover_w = resp.hover_pos().map(|p| view.s2w(p));
    // one reading of the pointer and the keys for the whole frame: the press (anchors), the release (commits) and the live keys
    let input = FrameInput::read(&ctx, app, &view, rect);
    let tol = 6.0 / app.canvas.scale as f64;
    let hover_ids = if app.canvas.mode == Mode::Select && matches!(app.canvas.drag, Drag::None) {
        hover_w
            .and_then(|p| app.pick_shape(p, tol))
            .and_then(|h| {
                let d = app.doc.data();
                d.loops
                    .iter()
                    .chain(d.parts.iter().flat_map(|p| p.loops.iter()))
                    .find(|l| l.id == h)
            })
            .map(|l| l.ops.clone())
            .unwrap_or_default()
    } else {
        vec![]
    };
    crate::hoverlink::shape(&ctx, hover_ids);
    let hover_ops = crate::hoverlink::ids(&ctx);
    let hover_op = crate::hoverlink::hovered_operation(&ctx);
    // object snap: ten pixels of reach, never to the shapes that are being moved or edited
    app.canvas.snap.tol_mm = 10.0 / app.canvas.scale as f64;
    app.canvas.snap_hit.set(None);
    let moving_sel = matches!(
        app.canvas.drag,
        Drag::Move { .. } | Drag::Resize { .. } | Drag::Rotate { .. }
    );
    app.canvas.snap.skip = match (&app.canvas.drag, app.canvas.node_edit) {
        (Drag::Move { .. } | Drag::Resize { .. } | Drag::Rotate { .. }, _) => {
            putiacnc_core::ids::positions(app.doc.data(), app.doc.selection())
        }
        (_, Some(id)) => app
            .doc
            .data()
            .loops
            .iter()
            .position(|l| l.id == id)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    };
    // the placed Parts are snap targets too (not the ones being moved): worked out once per frame
    app.canvas.snap.extra = if app.canvas.snap.osnap_on && !app.doc.data().instances.is_empty() {
        let skip = if moving_sel {
            app.doc.selection().clone()
        } else {
            Default::default()
        };
        app.instance_snap_shapes(&skip)
    } else {
        Vec::new()
    };

    let frame = CanvasFrame {
        policy,
        rect,
        sw,
        sh,
        zero,
        view,
        hover_w,
        input,
        tol,
        hover_ops,
        hover_op,
    };

    // ---------------------------------------------------------------- interaction
    let inter = app.canvas_interact(&ctx, &resp, &frame);

    // ---------------------------------------------------------------- render prep + pure paint
    sync_textures(&ctx, &app.doc, &mut app.canvas);
    let prep = RenderPrep {
        sel_info: app.sel_info(),
        part_ghosts: app.part_edit_ghosts(),
        stale_ops: app.stale_ops(),
        drawing_findings: (app.ui.step == crate::app::Step::Design).then(|| app.drawing_findings()),
    };
    let orect = render::paint(ui, &painter, &resp, app, &frame, &inter, &prep);

    // ---------------------------------------------------------------- floating overlays
    if part_edit_bar(&ctx, app, rect) {
        app.finish_part_edit();
    }
    if !app.ui.win.tools && !app.ui.win.machines {
        let frac = app.canvas.scale
            / crate::zoomcard::actual_scale(
                crate::zoomcard::display_dpi(&ctx, app.ui.prefs.display_dpi),
                ctx.pixels_per_point(),
            );
        overlays(&ctx, app, orect, frac);
        rotate_popup(&ctx, app, rect);
        // what the zoom card asked for takes effect on the next frame
        match app.canvas.zoom_act.take() {
            Some(crate::zoomcard::Act::By(f)) => {
                zoom_centre(&mut app.canvas, rect, f);
                ctx.request_repaint();
            }
            Some(crate::zoomcard::Act::To(t)) => {
                let f = t / frac.max(1e-6);
                zoom_centre(&mut app.canvas, rect, f);
                ctx.request_repaint();
            }
            Some(crate::zoomcard::Act::Fit) => {
                app.canvas.fit_pending = true;
                ctx.request_repaint();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    struct Rig {
        app: App,
        ctx: egui::Context,
        t: f64,
    }
    impl Rig {
        fn new() -> Self {
            let mut app = App::new(None);
            app.edit(None, |d| d.loops.clear());
            app.canvas.snap.snap_on = false;
            app.canvas.snap.osnap_on = false;
            app.canvas.fit_pending = false;
            app.canvas.view_touched = true;
            app.canvas.scale = 2.0;
            app.canvas.offset = Vec2::new(0.0, 700.0);
            Self {
                app,
                ctx: egui::Context::default(),
                t: 0.0,
            }
        }
        fn frame(&mut self, events: Vec<egui::Event>, modifiers: Modifiers) {
            self.t += 0.1;
            let _ = self.ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                    time: Some(self.t),
                    events,
                    modifiers,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| canvas(ui, &mut self.app));
                },
            );
        }
        fn drag(&mut self, start: Pos2, end: Pos2, modifiers: Modifiers) {
            self.frame(vec![], modifiers);
            self.frame(vec![egui::Event::PointerMoved(start)], modifiers);
            self.frame(
                vec![egui::Event::PointerButton {
                    pos: start,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                }],
                modifiers,
            );
            self.frame(
                vec![egui::Event::PointerMoved(start + (end - start) * 0.5)],
                modifiers,
            );
            self.frame(vec![egui::Event::PointerMoved(end)], modifiers);
            self.frame(
                vec![egui::Event::PointerButton {
                    pos: end,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers,
                }],
                Modifiers::NONE,
            );
        }
    }
    #[test]
    fn operations_picks_without_moving_until_arrange_is_on() {
        let mut r = Rig::new();
        r.app.edit(None, |d| {
            d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]
        });
        let id = r.app.doc.data().loops[0].id;
        let bb = |r: &Rig| shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        let before = bb(&r);
        // the left edge (world x 150, y 200) is at screen (308, 308)
        let (a, b) = (Pos2::new(308.0, 308.0), Pos2::new(368.0, 308.0));
        r.app.ui.step = crate::app::Step::Operations;
        r.app.canvas.mode = Mode::Rect;
        r.drag(a, b, Modifiers::NONE);
        assert_eq!(
            r.app.canvas.mode,
            Mode::Select,
            "no drawing tool in Operations"
        );
        assert_eq!(r.app.doc.data().loops.len(), 1, "nothing drawn");
        assert!(
            r.app.doc.selection().contains(&id),
            "the press selected the shape"
        );
        assert_eq!(bb(&r), before, "and moved nothing");
        // a handle of the selection does not resize it either
        r.drag(
            Pos2::new(308.0, 208.0),
            Pos2::new(280.0, 180.0),
            Modifiers::NONE,
        );
        assert_eq!(bb(&r), before, "no handles in Operations");
        r.app.ui.arrange = true;
        r.drag(a, b, Modifiers::NONE);
        assert!(
            (bb(&r)[0] - before[0] - 30.0).abs() < 0.01,
            "Arrange moves it: {:?}",
            bb(&r)
        );
        r.app.ui.step = crate::app::Step::Design;
        r.app.ui.arrange = false;
        r.drag(b, a, Modifiers::NONE);
        assert!(
            (bb(&r)[0] - before[0]).abs() < 0.01,
            "Design moves it: {:?}",
            bb(&r)
        );
    }
    #[test]
    fn shift_drags_in_a_straight_line_and_alt_or_ctrl_drags_off_the_grid() {
        let mut r = Rig::new();
        r.app.canvas.snap.snap_on = true;
        r.app.canvas.snap.snap_mm = 1.0;
        r.app.edit(None, |d| {
            d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]
        });
        let bb = |r: &Rig| shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        // 2 px per mm: world (x, y) is at screen (2x + 8, 708 - 2y). The left edge is grabbed at y 180, clear of its middle handle.
        let at = |x: f64, y: f64| Pos2::new((2.0 * x + 8.0) as f32, (708.0 - 2.0 * y) as f32);
        r.drag(at(150.0, 180.0), at(180.0, 169.0), Modifiers::SHIFT);
        let b = bb(&r);
        assert!(
            (b[0] - 180.0).abs() < 1e-6
                && (b[1] - 150.0).abs() < 1e-6
                && (b[2] - b[0] - 100.0).abs() < 1e-6,
            "Shift keeps it level: {b:?}"
        );
        // without a key the same drag moves it down as well
        r.drag(at(180.0, 180.0), at(210.0, 169.0), Modifiers::NONE);
        let b = bb(&r);
        assert!(
            (b[0] - 210.0).abs() < 1e-6 && (b[1] - 139.0).abs() < 1e-6,
            "{b:?}"
        );
        // 10.4 mm: the grid rounds the 0.4 mm away, Alt and Ctrl keep it
        for (m, from, want) in [
            (Modifiers::NONE, 210.0, 220.0),
            (Modifiers::ALT, 220.0, 230.4),
            (Modifiers::COMMAND, 230.4, 240.8),
        ] {
            r.drag(at(from, 170.0), at(from + 10.4, 170.0), m);
            assert!((bb(&r)[0] - want).abs() < 1e-3, "{m:?}: {:?}", bb(&r));
        }
    }
    #[test]
    fn the_hint_line_names_the_drag_keys_while_the_selection_moves() {
        let mut r = Rig::new();
        r.app.edit(None, |d| {
            d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]
        });
        let hint = "Shift: only horizontal, vertical or 45° \u{b7} Alt or Ctrl: no snapping";
        let shown = |r: &mut Rig| {
            r.t += 0.1;
            let out = r.ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0))),
                    time: Some(r.t),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| canvas(ui, &mut r.app));
                },
            );
            out.shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == hint))
        };
        r.app.ui.show_hints = false;
        assert!(!shown(&mut r));
        // mid-drag (pressed and moved, not released), even with the navigation hints turned off
        let (a, b) = (Pos2::new(308.0, 348.0), Pos2::new(368.0, 348.0));
        r.frame(vec![egui::Event::PointerMoved(a)], Modifiers::NONE);
        r.frame(
            vec![egui::Event::PointerButton {
                pos: a,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        r.frame(vec![egui::Event::PointerMoved(b)], Modifiers::NONE);
        assert!(matches!(r.app.canvas.drag, Drag::Move { .. }));
        assert!(shown(&mut r));
    }
    #[test]
    fn drawing_with_alt_and_shift_commits_a_centred_circle_even_if_keys_are_released_at_mouse_up() {
        let mut r = Rig::new();
        r.app.canvas.mode = Mode::Ellipse;
        r.app.canvas.shapes.circle_mode = false;
        r.drag(
            Pos2::new(400.0, 400.0),
            Pos2::new(460.0, 440.0),
            Modifiers::ALT | Modifiers::SHIFT,
        );
        assert_eq!(r.app.doc.data().loops.len(), 1);
        let b = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert!((b[2] - b[0] - (b[3] - b[1])).abs() < 0.01);
        assert!(((b[0] + b[2]) / 2.0 - 196.0).abs() < 0.01, "{b:?}");
        assert!(((b[1] + b[3]) / 2.0 - 154.0).abs() < 0.01, "{b:?}");
    }
    #[test]
    fn modified_clicks_cycle_overlaps_even_when_they_are_double_clicks() {
        for modifier in [Modifiers::ALT, Modifiers::CTRL] {
            let mut r = Rig::new();
            let shape = shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0);
            r.app.edit(None, |d| d.loops = vec![shape.clone(), shape]);
            let (id0, id1) = (r.app.doc.data().loops[0].id, r.app.doc.data().loops[1].id);
            let p = Pos2::new(308.0, 408.0);
            r.frame(vec![], modifier);
            for expected in [id1, id0, id1] {
                r.frame(vec![egui::Event::PointerMoved(p)], modifier);
                r.frame(
                    vec![egui::Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: modifier,
                    }],
                    modifier,
                );
                r.frame(
                    vec![egui::Event::PointerButton {
                        pos: p,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: modifier,
                    }],
                    Modifiers::NONE,
                );
                assert_eq!(
                    *r.app.doc.selection(),
                    [expected]
                        .into_iter()
                        .collect::<std::collections::BTreeSet<u64>>()
                );
                assert!(
                    r.app.canvas.node_edit.is_none(),
                    "Modified double-click must keep selecting instead of editing nodes"
                );
            }
        }
    }
    #[test]
    fn box_direction_changes_selection_and_a_duplicate_can_be_dragged() {
        let mut r = Rig::new();
        r.app.edit(None, |d| {
            d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]
        });
        let id0 = r.app.doc.data().loops[0].id;
        r.drag(
            Pos2::new(250.0, 380.0),
            Pos2::new(380.0, 480.0),
            Modifiers::NONE,
        );
        assert!(r.app.doc.selection().is_empty());
        r.drag(
            Pos2::new(380.0, 480.0),
            Pos2::new(250.0, 380.0),
            Modifiers::NONE,
        );
        assert_eq!(
            *r.app.doc.selection(),
            [id0]
                .into_iter()
                .collect::<std::collections::BTreeSet<u64>>()
        );
        r.app.duplicate_selection();
        let id1 = r.app.doc.data().loops[1].id;
        assert_ne!(id0, id1);
        r.drag(
            Pos2::new(308.0, 308.0),
            Pos2::new(328.0, 328.0),
            Modifiers::NONE,
        );
        assert_eq!(
            *r.app.doc.selection(),
            [id1]
                .into_iter()
                .collect::<std::collections::BTreeSet<u64>>()
        );
        assert_eq!(
            shapes::bbox(&r.app.doc.data().loops[0]).unwrap(),
            [150.0, 150.0, 250.0, 250.0]
        );
        assert_ne!(r.app.doc.data().loops[0].pts, r.app.doc.data().loops[1].pts);
    }

    #[test]
    fn multi_frame_drag_move_is_one_undo_step_and_marks_toolpath_stale() {
        let mut r = Rig::new();
        r.app.edit(None, |d| {
            d.loops = vec![shapes::new_rect([150.0, 150.0], [250.0, 250.0], 0.0, 0)]
        });
        let before = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        let ver_before = r.app.doc.edit_ver();
        let undo_before = r.app.doc.history().undo.len();
        let at = |x: f64, y: f64| Pos2::new((2.0 * x + 8.0) as f32, (708.0 - 2.0 * y) as f32);
        // Multi-frame drag across 4 intermediate pointer positions must coalesce into one undo step
        r.frame(vec![], Modifiers::NONE);
        r.frame(
            vec![egui::Event::PointerMoved(at(150.0, 180.0))],
            Modifiers::NONE,
        );
        r.frame(
            vec![egui::Event::PointerButton {
                pos: at(150.0, 180.0),
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        for x in [160.0, 175.0, 190.0, 200.0] {
            r.frame(
                vec![egui::Event::PointerMoved(at(x, 180.0))],
                Modifiers::NONE,
            );
        }
        r.frame(
            vec![egui::Event::PointerButton {
                pos: at(200.0, 180.0),
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        r.app.doc.end_continuous();
        let moved = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert!(
            (moved[0] - (before[0] + 50.0)).abs() < 1e-3,
            "expected +50mm move: {moved:?}"
        );
        assert!(
            r.app.doc.edit_ver() > ver_before,
            "edit version must advance"
        );
        assert!(
            r.app.gen_stale(),
            "toolpath must be marked stale after drag"
        );
        assert_eq!(
            r.app.doc.history().undo.len(),
            undo_before + 1,
            "multi-frame drag must produce exactly one undo step"
        );
        r.app.do_undo();
        let restored = shapes::bbox(&r.app.doc.data().loops[0]).unwrap();
        assert_eq!(
            restored, before,
            "single undo must restore exact pre-drag bbox"
        );
    }

    #[test]
    fn escape_cancels_draw_drag_without_adding_shape_or_undo_step() {
        let mut r = Rig::new();
        r.app.canvas.mode = Mode::Rect;
        let undo_before = r.app.doc.history().undo.len();
        let start = Pos2::new(300.0, 400.0);
        let mid = Pos2::new(380.0, 320.0);
        r.frame(vec![egui::Event::PointerMoved(start)], Modifiers::NONE);
        r.frame(
            vec![egui::Event::PointerButton {
                pos: start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        r.frame(vec![egui::Event::PointerMoved(mid)], Modifiers::NONE);
        assert!(
            matches!(r.app.canvas.drag, Drag::Draw { .. }),
            "draw drag should be active"
        );
        // Pressing Escape clears the active drag before mouse release
        r.frame(
            vec![egui::Event::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        handle_keys(&r.ctx, &mut r.app);
        assert!(
            matches!(r.app.canvas.drag, Drag::None),
            "Escape must cancel active drag"
        );
        r.frame(
            vec![egui::Event::PointerButton {
                pos: mid,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        assert!(
            r.app.doc.data().loops.is_empty(),
            "cancelled draw must add no shape"
        );
        assert_eq!(
            r.app.doc.history().undo.len(),
            undo_before,
            "cancelled draw must add no undo entry"
        );
    }
}
