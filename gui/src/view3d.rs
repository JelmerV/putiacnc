//! 3D preview: the simulated stock (height field) seen through an orbit camera, the toolpath and a
//! playback bar that replays the job move by move.
use putiacnc_core::i18n::{tr, tr_f};
use crate::app::App;
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use eframe::glow::{self, HasContext};
use putiacnc_core::model::ProjectData;
use putiacnc_core::replay::{Kind, Replay};
use putiacnc_core::sim::Sim;
use putiacnc_core::toolpath::{Cancel, Move, Output};
use std::sync::Arc;
use std::time::Duration;


pub const SPEEDS: [(f64, &str); 6] = [(1.0, "1×"), (5.0, "5×"), (20.0, "20×"), (60.0, "60×"), (200.0, "200×"), (1000.0, "1000×")];
const MAX_CELLS: usize = 800_000;

type V3 = [f32; 3];
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn norm(a: V3) -> V3 { let l = dot(a, a).sqrt().max(1e-9); [a[0] / l, a[1] / l, a[2] / l] }

pub struct State {
    pub sim: Option<Sim>,
    /// Which job the view shows: 0 = the main one, 1.. = a separate piece of stock (inlay plug), in the order of `App::pieces`.
    pub part: usize,
    /// The part the simulation was built for.
    pub built_part: usize,
    /// A warning's move to jump to once the simulation of its part is built.
    pub goto_mv: Option<usize>,
    /// The G-code text played back as steps (what the machine will do): the preview plays this, not the generator's own list of moves.
    pub rp: std::sync::Arc<putiacnc_core::replay::Replay>,
    /// A line of the G-code the person clicked: the preview goes to where the machine is when it reaches that line's event
    /// (`gcodelink::step_for_line`).
    pub goto_line: Option<usize>,
    /// The line of the G-code each step comes from (`rp.info`), for the link between the G-code tab and the steps (`gcodelink`).
    pub step_lines: Vec<usize>,
    /// Where the program stops for the operator (time, message), from operations that are shown.
    pub stops: Vec<(f64, String)>,
    /// The spindle starting or stopping: (step, on).
    pub spindle: Vec<(usize, bool)>,
    pub ver: u64,
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: V3,
    /// Orthographic projection instead of perspective.
    pub ortho: bool,
    /// How far behind the target the orthographic eye sits (mm): beyond the whole stock.
    pub back: f32,
    pub framed: bool,
    /// The camera is gliding to a view picked on the view cube.
    pub anim: Option<crate::viewcube::Anim>,
    /// End time (minutes) of every move, and the total.
    pub cum: Vec<f64>,
    /// Per operation: left out of the preview (what the sim was built with).
    pub hid: Vec<bool>,
    pub total: f64,
    pub t: f64,
    pub playing: bool,
    pub speed_idx: usize,
    /// Fraction to jump to after the first build (testing aid).
    pub init_frac: Option<f64>,
    pub gen: u64,
    pub uploaded: Option<(u64, usize)>,
    /// The simulation is still replaying the moves up to the play position.
    pub catching_up: bool,
    pub last_upload: Option<std::time::Instant>,
    pub glres: std::sync::Arc<std::sync::Mutex<GlRes>>,
    pub pending: std::sync::Arc<PendingHeightmap>,
    /// The simulation being made on a worker thread (`prepare`): ahead of the view being opened, or while it waits for it.
    pub prep: Option<Prep>,
    /// The view is waiting for `prep`: it shows that it is getting ready.
    pub loading: bool,
    prep_failed: bool,
}

/// Pending heightmap upload `(nx, ny, heights)` handed from the UI thread to the GL paint callback.
pub type PendingHeightmap = std::sync::Mutex<Option<(usize, usize, Vec<f32>)>>;

/// What a simulation is made for: the program version, the part and the operations left out.
type PrepKey = (u64, usize, Vec<bool>);

/// A simulation made on a worker thread for the current toolpath and visibility.
pub struct Prep { key: PrepKey, job: crate::jobs::Job<Option<Prepared>>, cancel: Cancel }

impl Drop for Prep {
    fn drop(&mut self) { self.cancel.cancel(); }
}

struct Prepared {
    sim: Sim,
    rp: Arc<Replay>,
    step_lines: Vec<usize>,
    cum: Vec<f64>,
    stops: Vec<(f64, String)>,
    spindle: Vec<(usize, bool)>,
    total: f64,
}

impl Prepared {
    fn new(data: &ProjectData, out: Option<&Output>, hid: Vec<bool>) -> Self {
        let mut sim = Sim::new(data, cells(&data.stock));
        sim.skip = hid;
        let rp = Arc::new(out.map(|o| putiacnc_core::replay::replay(&o.lines, data)).unwrap_or_default());
        let mut total = 0.0;
        let cum: Vec<_> = rp.moves.iter().map(|m| {
            if !sim.skip.get(m.op).copied().unwrap_or(false) { total += m.dt; }
            total
        }).collect();
        let mut step_lines = Vec::with_capacity(rp.info.len());
        let mut stops = Vec::new();
        let mut spindle = Vec::new();
        for (i, info) in rp.info.iter().enumerate() {
            step_lines.push(info.line);
            match &info.kind {
                Kind::Stop(msg) if !sim.skip.get(rp.moves[i].op).copied().unwrap_or(false) => stops.push((cum[i], msg.clone())),
                Kind::Spindle(on) => spindle.push((i, *on)),
                _ => {}
            }
        }
        Self { sim, rp, step_lines, cum, stops, spindle, total }
    }
}

/// Whether the simulation is made on a worker thread. The tests build it in the frame, so that a few frames give a finished view.
const BACKGROUND: bool = !cfg!(test);

impl Default for State {
    fn default() -> Self {
        State { sim: None, part: 0, built_part: 0, goto_mv: None, rp: Default::default(), goto_line: None, step_lines: vec![], stops: vec![], spindle: vec![], ver: u64::MAX, yaw: -1.15, pitch: 0.62, dist: 300.0, target: [0.0; 3], ortho: false, back: 1000.0, framed: false, anim: None, cum: vec![], hid: vec![], total: 0.0, t: 0.0,
            playing: false, speed_idx: 2, init_frac: None, gen: 0, uploaded: None, catching_up: false, last_upload: None, glres: Default::default(), pending: Default::default(),
            prep: None, loading: false, prep_failed: false }
    }
}

struct Cam { eye: V3, f: V3, r: V3, u: V3, focal: f32, c: Pos2, ortho: bool, target: V3, half: f32 }

impl Cam {
    fn new(s: &State, rect: Rect) -> Cam {
        let (cy, sy) = (s.yaw.cos(), s.yaw.sin());
        let (cp, sp) = (s.pitch.cos(), s.pitch.sin());
        let eye = [s.target[0] + s.dist * cp * cy, s.target[1] + s.dist * cp * sy, s.target[2] + s.dist * sp];
        let f = norm(sub(s.target, eye));
        let r = norm(cross(f, [0.0, 0.0, 1.0]));
        let u = cross(r, f);
        let tanh = (35.0_f32.to_radians() * 0.5).tan();
        let focal = rect.height() * 0.5 / tanh;
        // orthographic: the eye moves back past the whole stock and the picture keeps the size it has at the target
        let eye = if s.ortho { [s.target[0] - f[0] * s.back, s.target[1] - f[1] * s.back, s.target[2] - f[2] * s.back] } else { eye };
        Cam { eye, f, r, u, focal, c: rect.center(), ortho: s.ortho, target: s.target, half: s.dist * tanh }
    }
    fn p(&self, q: V3) -> Option<Pos2> {
        if self.ortho {
            let d = sub(q, self.target);
            let k = self.focal / (self.half / (35.0_f32.to_radians() * 0.5).tan());
            return Some(Pos2::new(self.c.x + dot(d, self.r) * k, self.c.y - dot(d, self.u) * k));
        }
        let d = sub(q, self.eye);
        let z = dot(d, self.f);
        if z < 1.0 { return None; }
        Some(Pos2::new(self.c.x + dot(d, self.r) / z * self.focal, self.c.y - dot(d, self.u) / z * self.focal))
    }
}

fn zoom_at(st: &mut State, rect: Rect, pointer: Pos2, distance: f32) {
    st.anim = None;
    if distance == st.dist || rect.height() <= 0.0 { return; }
    let cam = Cam::new(st, rect);
    // Move the perspective eye along the cursor ray. In orthographic mode the
    // same sideways shift compensates for the change in scale.
    let offset = (pointer - cam.c) * ((st.dist - distance) / cam.focal);
    for (i, target) in st.target.iter_mut().enumerate() {
        *target += cam.r[i] * offset.x - cam.u[i] * offset.y;
    }
    st.dist = distance;
}

impl App {
    /// The lines of the G-code the preview is at, for the G-code tab to highlight: every line of the event that wrote the line of the step
    /// in progress (through the source map, `gcodelink::lines_for_step`, whatever the post writes); `None` while the preview is not in step
    /// with this program.
    pub fn current_gcode_lines(&self) -> Option<std::ops::Range<usize>> {
        let st = &self.ui.v3;
        if self.gen_stale() || st.ver != self.tp.state.out_ver || st.built_part != st.part || st.rp.moves.is_empty() { return None; }
        let i = st.cum.partition_point(|&c| c <= st.t + 1e-12).min(st.rp.moves.len() - 1);
        putiacnc_core::gcodelink::lines_for_step(self.gcode_source(st.part), &st.step_lines, i)
    }

    /// The source map of the program of a part (0 = the main stock, n = the n-th plug piece): `Output.source`, empty when there is none.
    pub fn gcode_source(&self, part: usize) -> &[Option<usize>] {
        let o = match part.checked_sub(1) { Some(i) => self.tp.state.pieces.get(i).map(|pp| &pp.output), None => self.tp.state.output.as_ref() };
        o.map_or(&[][..], |o| o.source.as_slice())
    }

    /// The job the 3D view shows: the project itself, or one separate piece of stock (its stock and its shapes, in its own frame).
    pub fn v3_data(&self) -> &putiacnc_core::ProjectData {
        match self.ui.v3.part.checked_sub(1).and_then(|i| self.tp.state.pieces.get(i)) { Some(pp) => &pp.job.data, None => self.doc.data() }
    }
}

fn fmt_time(min: f64) -> String {
    let s = (min * 60.0).round().max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The operations the 3D view leaves out: the hidden ones, or all but the one shown alone.
fn hidden(app: &App) -> Vec<bool> {
    app.doc.data().ops.iter().map(|o| match app.canvas.solo_op {Some(id)=>id!=o.id,None=>app.doc.data().hidden_ops.contains(&o.id)}).collect()
}

/// How many cells the simulation of `stock` gets: the height texture is at most 4096 texels wide.
fn cells(stk: &putiacnc_core::model::Stock) -> usize { (stk.w * stk.h / (stk.w.max(stk.h) / 4000.0).powi(2)).min(MAX_CELLS as f64) as usize }

/// Starts a preview for this output, or reuses the work started while the viewer was closed.
fn ensure_prep(app: &mut App, ctx: &egui::Context, key: PrepKey) {
    if app.ui.v3.prep.as_ref().is_some_and(|p| p.key == key) { return; }
    let (data, out) = match key.1.checked_sub(1).and_then(|i| app.tp.state.pieces.get(i)) {
        Some(pp) => (Arc::new(pp.job.data.clone()), Some(pp.output.clone())),
        None => (
            app.tp.state.out_from.clone().unwrap_or_else(|| app.doc.edit_snapshot()),
            app.tp.state.output.clone(),
        ),
    };
    let hid = key.2.clone();
    let cancel = Cancel::new();
    let worker_cancel = cancel.clone();
    let job = crate::jobs::Job::spawn(ctx, "3d-preview", move || {
        if worker_cancel.is_cancelled() { return None; }
        let mut ready = Prepared::new(&data, out.as_deref(), hid);
        while !worker_cancel.is_cancelled() {
            if ready.sim.advance_for(&ready.rp.moves, ready.rp.moves.len(), Some(Duration::from_millis(20))) {
                return Some(ready);
            }
        }
        None
    });
    app.ui.v3.prep = Some(Prep { key, job, cancel });
}

/// Prepare the current output as soon as generation has settled while the 3D view is closed.
pub fn prepare(app: &mut App, ctx: &egui::Context) {
    if !BACKGROUND { return; }
    if app.gen_stale() || app.tp.state.output.is_none() {
        app.ui.v3.prep = None;
        return;
    }
    let part = if app.ui.v3.part <= app.tp.state.pieces.len() { app.ui.v3.part } else { 0 };
    let key = (app.tp.state.out_ver, part, hidden(app));
    let st = &app.ui.v3;
    let built = st.sim.is_some() && st.ver == key.0 && st.built_part == part && st.hid == key.2;
    if built { app.ui.v3.prep = None; }
    else { ensure_prep(app, ctx, key); }
}

/// Paint the status on the first frame, without waiting for a floating area's sizing pass.
fn status_card(ui: &mut Ui, rect: Rect, text: &str, loading: bool) {
    let style = egui::Frame::popup(ui.style());
    let painter = ui.painter_at(rect);
    let icon_space = if loading { 25.0 } else { 0.0 };
    let padding = icon_space + 20.0;
    let label = painter.layout(
        text.to_owned(),
        egui::TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
        (rect.width() - padding).max(1.0),
    );
    let card = Rect::from_center_size(rect.center(), Vec2::new(label.size().x + padding, label.size().y.max(18.0) + 16.0));
    painter.rect(card, style.rounding, style.fill, style.stroke);
    let pos = card.left_center() + Vec2::new(10.0, 0.0);
    if loading {
        let spinner = Rect::from_center_size(pos + Vec2::new(9.0, 0.0), Vec2::splat(18.0));
        ui.put(spinner, egui::Spinner::new().size(18.0));
    }
    let text_pos = pos + Vec2::new(icon_space, -label.size().y / 2.0);
    painter.galley(text_pos, label, ui.visuals().text_color());
}

/// Keep the simulation in step with the toolpath and the playback position.
fn sync(app: &mut App, ctx: &egui::Context) {
    let stale = app.gen_stale();
    app.ui.v3.loading = stale;
    app.ui.v3.prep_failed = false;
    if stale {
        app.ui.v3.prep = None;
        return;
    }
    if app.ui.v3.part > app.tp.state.pieces.len() { app.ui.v3.part = 0; }
    let hid = hidden(app);
    let st = &app.ui.v3;
    let same_output = st.sim.is_some() && st.ver == app.tp.state.out_ver && st.built_part == st.part;
    let only_hid = same_output && st.hid != hid;
    let rebuild = !same_output || only_hid;
    let mut made = None;
    if BACKGROUND && rebuild {
        let key = (app.tp.state.out_ver, st.part, hid.clone());
        ensure_prep(app, ctx, key);
        let st = &mut app.ui.v3;
        match st.prep.as_ref().map(|p| p.job.poll()) {
            Some(crate::jobs::Poll::Ready(Some(ready))) => { made = Some(ready); st.prep = None; }
            Some(crate::jobs::Poll::Running) => { st.loading = true; return; }
            _ => { st.prep_failed = true; return; }
        }
    } else {
        app.ui.v3.prep = None;
    }
    let (data, out) = match app.ui.v3.part.checked_sub(1).and_then(|i| app.tp.state.pieces.get(i)) {
        Some(pp) => (&pp.job.data, Some(&pp.output)),
        None => (app.doc.data(), app.tp.state.output.as_ref()),
    };
    let st = &mut app.ui.v3;
    if rebuild {
        let other_part = st.built_part != st.part;
        let was_end = st.t >= st.total - 1e-9 || other_part;
        let frac = if st.total > 0.0 { st.t / st.total } else { 0.0 };
        let Prepared { sim, rp, step_lines, cum, stops, spindle, total } =
            made.unwrap_or_else(|| Prepared::new(data, out.map(Arc::as_ref), hid.clone()));
        st.sim = Some(sim);
        st.hid = hid;
        st.gen += 1;
        st.rp = rp;
        st.step_lines = step_lines;
        st.cum = cum;
        st.stops = stops;
        st.spindle = spindle;
        st.total = total;
        st.t = if was_end { st.total } else if only_hid { st.total * frac } else { st.t.min(st.total) };
        st.ver = app.tp.state.out_ver;
        if other_part { st.framed = false; st.playing = false; }
        st.built_part = st.part;
        if st.total > 0.0 { if let Some(f) = st.init_frac.take() { st.t = if f < 0.0 { st.stops.get((-f) as usize - 1).map_or(0.0, |s| s.0) } else { st.total * f }; } }
        if !st.framed { frame(st, &data.stock); }
        // The playback controls and G-code panel were laid out before the simulation was installed.
        ctx.request_repaint();
    }
    let rp = st.rp.clone();
    let moves: &[Move] = &rp.moves;
    if st.built_part == st.part {
        // a warning points at one of the generator's moves; the same place in the text's steps is the first one of that operation and pass that passes through it
        if let Some(mv) = st.goto_mv.take() {
            let at = out.and_then(|o| o.moves.get(mv)).map(|g| (g.op, g.pass, g.cut, g.to));
            let step = at.and_then(|(op, pass, cut, p)| {
                let near = |m: &Move| { let (a, b) = (m.from, m.to); let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]; let l2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2]; let t = if l2 > 0.0 { (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / l2).clamp(0.0, 1.0) } else { 0.0 }; ((a[0] + d[0] * t - p[0]).powi(2) + (a[1] + d[1] * t - p[1]).powi(2) + (a[2] + d[2] * t - p[2]).powi(2)).sqrt() < 0.03 };
                moves.iter().position(|m| m.op == op && m.cut == cut && (m.pass == pass || !cut) && near(m))
            });
            if let Some(&c) = step.and_then(|i| st.cum.get(i)) { st.t = c; st.playing = false; }
        }
    }
    // a line of the G-code was clicked: go to where the machine is just before it runs the event of that line (the source map)
    if st.built_part == st.part && out.is_some() {
        if let Some(line) = st.goto_line.take() {
            let step = putiacnc_core::gcodelink::step_for_line(out.map_or(&[][..], |o| o.source.as_slice()), &st.step_lines, line);
            st.t = if step == 0 { 0.0 } else { st.cum.get(step - 1).copied().unwrap_or(st.total) };
            st.playing = false;
        }
    }
    // for recording the demo: the replay time (minutes) is read from a file, so every frame is exact whatever the machine's frame rate
    if let Some(v) = std::env::var_os("PUTIACNC_T_FILE").and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| t.trim().parse::<f64>().ok()) {
        st.t = v.clamp(0.0, st.total);
        st.playing = true; // only so the play button shows as playing; the time is set from the file every frame
        // Demo recording mode: re-read replay timestamp file while active.
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    if st.playing && std::env::var_os("PUTIACNC_T_FILE").is_none() {
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        let next = st.t + dt * SPEEDS[st.speed_idx].0 / 60.0;
        // the program stops where it says M0, like the machine: playback waits there until Play is pressed again
        let stop = st.stops.iter().map(|s| s.0).find(|&c| c > st.t + 1e-12 && c <= next + 1e-12);
        match stop {
            Some(c) => { st.t = c; st.playing = false; }
            None => { st.t = next; if st.t >= st.total { st.t = st.total; st.playing = false; } }
        }
        ctx.request_repaint();
    }
    let idx = st.cum.partition_point(|&c| c <= st.t + 1e-12);
    // the simulation catches up in slices, so the window keeps answering while a long program is replayed
    if let Some(sim) = st.sim.as_mut() {
        // a slow frame (software drawing, big window) gets a longer slice, so the replay does not crawl
        let slice = (ctx.input(|i| i.stable_dt) * 0.6).clamp(0.010, 0.05);
        st.catching_up = !sim.advance_for(moves, idx, Some(std::time::Duration::from_secs_f32(slice)));
        if st.catching_up { ctx.request_repaint(); }
        else if let Some(m) = moves.get(sim.done) {
            // the move in progress is cut as far as the cutter has got
            let start = if sim.done > 0 { st.cum.get(sim.done - 1).copied().unwrap_or(0.0) } else { 0.0 };
            let f = if m.dt > 1e-12 { ((st.t - start) / m.dt).clamp(0.0, 1.0) } else { 1.0 };
            sim.advance_into(moves, f);
        }
    }
}

pub(crate) fn frame(st: &mut State, stock: &putiacnc_core::model::Stock) {
    st.target = [stock.w as f32 / 2.0, stock.h as f32 / 2.0, -(stock.t as f32) / 2.0];
    let diag = ((stock.w * stock.w + stock.h * stock.h + stock.t * stock.t) as f32).sqrt();
    st.dist = diag * 1.9;
    st.back = diag * 3.0 + 100.0;
    if let Some(z) = std::env::var("PUTIACNC_ZOOM").ok().and_then(|s| s.parse::<f32>().ok()) { st.dist *= z; st.target = [stock.w as f32 * 0.35, stock.h as f32 * 0.55, 0.0]; }
    st.framed = true;
}

/// An underlined tab row (`Export`'s panel), with a small amber count after the label of any tab whose number is not zero (warnings
/// waiting there).
pub fn tabs_badged<T: PartialEq + Copy>(ui: &mut Ui, theme: &crate::theme::Theme, cur: &mut T, items: &[(T, &str, usize)]) {
    let (accent, strong) = (theme.accent, theme.text());
    let weak = ui.visuals().weak_text_color();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (tab, label, badge) in items {
            let sel = *cur == *tab;
            let font = egui::TextStyle::Body.resolve(ui.style());
            let galley = ui.painter().layout_no_wrap(label.to_string(), font, if sel { strong } else { weak });
            let badge_w = if *badge > 0 { 22.0 } else { 0.0 };
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + 28.0 + badge_w, 26.0), Sense::click());
            let resp = if *badge > 0 { resp.on_hover_text(putiacnc_core::i18n::tr_n(*badge as u64, "{n} warning in this tab", "{n} warnings in this tab")) } else { resp };
            if resp.hovered() && !sel { ui.painter().rect_filled(rect.shrink2(Vec2::new(0.0, 3.0)), 6.0, ui.visuals().widgets.hovered.weak_bg_fill); }
            let col = if sel || resp.hovered() { strong } else { weak };
            let gw = galley.size().x;
            let lx = rect.center().x - (gw + badge_w) / 2.0;
            ui.painter().galley(Pos2::new(lx, rect.center().y - galley.size().y / 2.0), galley, col);
            if *badge > 0 {
                let amber = crate::msg::colour(crate::app::Level::Warning, theme.dark);
                let c = Pos2::new(lx + gw + 4.0 + 9.0, rect.center().y);
                ui.painter().circle_filled(c, 9.0, amber);
                let t = if *badge > 9 { "9+".to_string() } else { badge.to_string() };
                ui.painter().text(c, egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(11.0), Color32::from_rgb(30, 20, 0));
            }
            if sel { ui.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left() + 8.0, rect.bottom() - 2.0), Pos2::new(rect.right() - 8.0, rect.bottom())), 1.0, accent); }
            if resp.clicked() { *cur = *tab; }
        }
    });
}

/// Painted play / pause / restart glyphs.
fn glyph_button(ui: &mut Ui, kind: u8, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
    let resp = resp.on_hover_text(tip);
    if resp.hovered() { ui.painter().rect_filled(rect, 5.0, ui.visuals().widgets.hovered.weak_bg_fill); }
    let col = ui.visuals().text_color();
    let c = rect.center();
    let p = ui.painter();
    match kind {
        0 => { p.add(Shape::convex_polygon(vec![c + Vec2::new(-4.5, -6.0), c + Vec2::new(-4.5, 6.0), c + Vec2::new(6.0, 0.0)], col, Stroke::NONE)); }
        1 => { p.rect_filled(Rect::from_center_size(c + Vec2::new(-3.5, 0.0), Vec2::new(3.5, 12.0)), 1.0, col); p.rect_filled(Rect::from_center_size(c + Vec2::new(3.5, 0.0), Vec2::new(3.5, 12.0)), 1.0, col); }
        _ => { p.rect_filled(Rect::from_center_size(c + Vec2::new(-5.0, 0.0), Vec2::new(2.5, 12.0)), 1.0, col);
               p.add(Shape::convex_polygon(vec![c + Vec2::new(6.0, -6.0), c + Vec2::new(6.0, 6.0), c + Vec2::new(-3.0, 0.0)], col, Stroke::NONE)); }
    }
    resp
}

/// Restart, play, the progress slider and the time. It fills the width it is given; the speed box and the
/// view toggles sit to its right, in the bottom bar (`panels::tool_bar`).
pub fn play_bar(ui: &mut Ui, v3: &mut State) {
    let have = v3.total > 0.0 && !v3.loading && !v3.prep_failed;
    crate::widgets::why_ui(ui.add_enabled_ui(have, |ui| {
        if glyph_button(ui, 2, tr("Restart from the beginning")).clicked() { v3.t = 0.0; v3.playing = true; }
        let playing = v3.playing;
        if glyph_button(ui, if playing { 1 } else { 0 }, if playing { tr("Pause") } else { tr("Play") }).clicked() {
            if playing { v3.playing = false; } else { if v3.t >= v3.total - 1e-9 { v3.t = 0.0; } v3.playing = true; }
        }
    }), (!have).then(|| tr("No toolpath to play yet")));
    let label = format!("{} / {}", fmt_time(v3.t), fmt_time(v3.total));
    // room for the longest time this job can show (its total), at most 3 digits of minutes: no spare space either side
    let digits = ((v3.total.max(0.0) as u64).to_string().len()).clamp(1, 3);
    let wide = "0".repeat(digits);
    let lw = crate::panels::tw(ui, &format!("{wide}:00 / {wide}:00")) + 2.0;
    // the slider takes everything the time label leaves
    ui.spacing_mut().slider_width = (ui.available_width() - lw - 2.0 * ui.spacing().item_spacing.x - 8.0).max(40.0);
    let total = v3.total.max(1e-6);
    let mut t = v3.t;
    let r = ui.add_enabled(have, egui::Slider::new(&mut t, 0.0..=total).show_value(false)).on_disabled_hover_text(tr("No toolpath to play yet"));
    if r.changed() { v3.t = t; v3.playing = false; }
    ui.allocate_ui_with_layout(Vec2::new(lw, ui.spacing().interact_size.y), egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(label); });
}

/// The playback speed box, `width` wide (the width of the Guides button in the 2D bar, so the toggles next to it stay put).
pub fn speed_box(ui: &mut Ui, v3: &mut State, width: f32) {
    crate::widgets::why_ui(ui.add_enabled_ui(v3.total > 0.0, |ui| {
        egui::ComboBox::from_id_source("speed").width(width).selected_text(SPEEDS[v3.speed_idx].1).show_ui(ui, |ui| {
            for (i, (_, n)) in SPEEDS.iter().enumerate() { ui.selectable_value(&mut v3.speed_idx, i, *n); }
        }).response.on_hover_text(tr("Playback speed relative to the machine's real time"));
    }), (!(v3.total > 0.0)).then(|| tr("No toolpath to play yet")));
}

pub fn preview(ui: &mut Ui, app: &mut App) {
    let ctx = ui.ctx().clone();
    sync(app, &ctx);
    let renderer_ready = warm_gl(ui, app);
    let (resp, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = resp.rect;
    let painter = painter.with_clip_rect(rect);
    let dark = app.ui.theme.dark;
    // hint line, as wide as the view (it can be hidden in Preferences)
    let show_hint = app.ui.show_hints;
    let hint = show_hint.then(|| egui::Area::new(egui::Id::new("hint3d")).order(egui::Order::Middle).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(rect.left_bottom() + egui::Vec2::new(12.0, -10.0)).interactable(false).show(&ctx, |ui| {
        ui.set_max_width((rect.width() - 24.0).max(120.0));
        ui.label(egui::RichText::new(tr("Drag: orbit  ·  Right-drag or Shift-drag: pan  ·  Scroll or pinch: zoom  ·  F: fit  ·  Double-click: reset")).weak());
    }));
    // where the things drawn over the bottom of the view start: above the hint, however many lines it wraps to in a narrow view (at the
    // bottom of the view when it is hidden)
    let above_hint = hint.map_or(rect.bottom() - 10.0, |h| h.response.rect.top().min(rect.bottom() - 34.0));

    // camera controls
    crate::viewcube::step(&mut app.ui.v3, &ctx);
    {
        let stock = app.v3_data().stock.clone();
        let st = &mut app.ui.v3;
        if resp.dragged() { st.anim = None; }
        let pan = resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary)
            || (resp.dragged_by(egui::PointerButton::Primary) && ctx.input(|i| i.modifiers.shift));
        if pan {
            let cam = Cam::new(st, rect);
            let d = resp.drag_delta();
            let k = st.dist / cam.focal;
            for i in 0..3 { st.target[i] += (-cam.r[i] * d.x + cam.u[i] * d.y) * k; }
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            st.yaw -= d.x * 0.008;
            st.pitch = (st.pitch + d.y * 0.008).clamp(0.0, 1.57);
        }
        if let Some(pointer) = resp.hover_pos() {
            let s = ctx.input(|i| i.smooth_scroll_delta.y);
            if s != 0.0 {
                zoom_at(st, rect, pointer, (st.dist * (-s * 0.0015).exp()).clamp(5.0, 20000.0));
            }
            // a pinch on a trackpad, or Ctrl and the wheel
            let z = crate::zoomcard::pinch(&ctx);
            if (z - 1.0).abs() > 1e-4 {
                zoom_at(st, rect, pointer, (st.dist / z).clamp(5.0, 20000.0));
            }
        }
        if resp.double_clicked() { st.framed = false; st.yaw = -1.15; st.pitch = 0.62; frame(st, &stock); }
    }

    // the view cube, top right
    crate::viewcube::show(&ctx, app, rect);
    // The preview is still being prepared.
    if app.ui.v3.prep_failed { status_card(ui, rect, tr("Could not prepare the 3D preview"), false); }
    else if !renderer_ready || app.ui.v3.loading { status_card(ui, rect, tr("Preparing the 3D preview…"), true); }

    // a job with plugs on separate pieces of stock: which piece the preview shows
    if !app.tp.state.pieces.is_empty() {
        let names: Vec<String> = app.tp.state.pieces.iter().map(|pp| tr_f("Plug piece (operation {n})", &[("n", &(pp.job.op_index + 1))])).collect();
        let mut part = app.ui.v3.part;
        egui::Area::new(egui::Id::new("v3_part")).order(egui::Order::Middle).pivot(egui::Align2::LEFT_BOTTOM).fixed_pos(Pos2::new(rect.left() + 12.0, above_hint - 8.0)).show(&ctx, |ui| {
            // the two tabs, or a list when there are more pieces or the view is too narrow for both tabs (a 2D + 3D view in Italian)
            let pad = 2.0 * ui.spacing().button_padding.x + 8.0;
            let tabs_w = crate::panels::tw(ui, tr("Main stock")) + crate::panels::tw(ui, tr("Plug piece")) + 2.0 * pad;
            if names.len() == 1 && tabs_w <= rect.width() - 24.0 {
                let (c, _) = crate::zoomcard::seg2(ui, [tr("Main stock"), tr("Plug piece")], [tr("Shows the main stock, where the pocket is cut"), tr("Shows the separate piece of stock the plug is cut from (its own G-code file)")], part.min(1));
                if let Some(i) = c { part = i; }
            } else {
                egui::ComboBox::from_id_source("v3_part_pick").selected_text(if part == 0 { tr("Main stock").to_string() } else { names[part - 1].clone() }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut part, 0, tr("Main stock"));
                    for (i, n) in names.iter().enumerate() { ui.selectable_value(&mut part, i + 1, n.as_str()); }
                });
            }
        });
        if app.ui.v3.part != part {
            app.ui.v3.part = part;
            ctx.request_repaint();
            return;
        }
    }
    if !renderer_ready || app.ui.v3.loading || app.ui.v3.prep_failed { return; }
    let cam = Cam::new(&app.ui.v3, rect);
    let Some(sim) = app.ui.v3.sim.as_ref() else { return };
    let (w, h, t) = (sim.w as f32, sim.h as f32, sim.t as f32);
    let cell = sim.cell as f32;
    // hand the new heights to the GPU only when the simulation changed
    let stamp = (app.ui.v3.gen, sim.rev as usize);
    // while catching up the copy for the GPU is made a few times a second only
    let due = !app.ui.v3.catching_up || app.ui.v3.last_upload.is_none_or(|t| t.elapsed().as_millis() > 150);
    if app.ui.v3.uploaded != Some(stamp) && due {
        *app.ui.v3.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some((sim.nx, sim.ny, sim.z.clone()));
        app.ui.v3.uploaded = Some(stamp);
        app.ui.v3.last_upload = Some(std::time::Instant::now());
    }
    let col = |c: Color32| [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0];
    let u = Uniforms {
        eye: cam.eye, f: cam.f, r: cam.r, u: cam.u, tanh: (35.0_f32.to_radians() * 0.5).tan(), ortho: if cam.ortho { cam.half } else { 0.0 },
        bx: [w, h, t], cell, n: [sim.nx as i32, sim.ny as i32],
        wood: col(app.ui.theme.material(&app.v3_data().stock.mat).top),
        floor: col(if dark { Color32::from_rgb(70, 70, 76) } else { Color32::from_rgb(120, 120, 128) }),
        side: col(app.ui.theme.material(&app.v3_data().stock.mat).side),
        grain: app.ui.theme.material(&app.v3_data().stock.mat).grain,
        rings: app.ui.theme.material(&app.v3_data().stock.mat).rings,
        brush: app.ui.theme.material(&app.v3_data().stock.mat).brush,
    };
    let (glres, pending) = (app.ui.v3.glres.clone(), app.ui.v3.pending.clone());
    painter.add(egui::PaintCallback {
        rect,
        callback: std::sync::Arc::new(eframe::egui_glow::CallbackFn::new(move |info, p| draw_gl(&glres, &pending, &u, &info, p))),
    });
    let Some(sim) = app.ui.v3.sim.as_ref() else { return };

    // where the tool is now and which clamps it is in the way of (the cutter, or the holder when the machine and the tool say how big it is)
    let now = tool_now(app);
    let contacts: Vec<(usize, putiacnc_core::checks::Part)> = match &now {
        Some(n) if app.canvas.overlays.clamps => {
            let d = app.v3_data();
            let r = putiacnc_core::checks::tool_of(d, n.op, n.which).map_or(0.0, |t| t.dia / 2.0);
            let h = putiacnc_core::checks::holder_of(d, n.op, n.which);
            d.clamps.iter().enumerate().filter_map(|(i, c)| putiacnc_core::checks::clamp_contact(c, n.tip, r, h).map(|p| (i, p))).collect()
        }
        _ => vec![],
    };

    // clamps: translucent red boxes from the table to their top; one the tool is in the way of turns solid
    for (ci, c) in app.v3_data().clamps.iter().enumerate().filter(|_| app.canvas.overlays.clamps) {
        let hit = contacts.iter().any(|(i, _)| *i == ci);
        let (z0, z1) = (-(app.v3_data().stock.t as f32), c.height as f32);
        let (x0, y0, x1, y1) = (c.x as f32, c.y as f32, (c.x + c.w) as f32, (c.y + c.h) as f32);
        let corner = |i: usize, z: f32| cam.p([if i == 1 || i == 2 { x1 } else { x0 }, if i >= 2 { y1 } else { y0 }, z]);
        let fill = Color32::from_rgba_unmultiplied(0xe0, 0x1b, 0x24, if hit { 185 } else { 70 });
        let edge = Stroke::new(if hit { 2.5_f32 } else { 1.5_f32 }, Color32::from_rgb(0xe0, 0x1b, 0x24));
        for i in 0..4 {
            let j = (i + 1) % 4;
            if let (Some(a), Some(b), Some(c2), Some(d)) = (corner(i, z0), corner(j, z0), corner(j, z1), corner(i, z1)) {
                painter.add(Shape::convex_polygon(vec![a, b, c2, d], fill, Stroke::NONE));
            }
        }
        let top: Vec<Pos2> = (0..4).filter_map(|i| corner(i, z1)).collect();
        if top.len() == 4 { painter.add(Shape::convex_polygon(top.clone(), fill, edge)); }
        for i in 0..4 {
            if let (Some(a), Some(b)) = (corner(i, z0), corner(i, z1)) { painter.line_segment([a, b], edge); }
            if let (Some(a), Some(b)) = (corner(i, z0), corner((i + 1) % 4, z0)) { painter.line_segment([a, b], edge); }
        }
    }

    // toolpath (pre-tessellated mesh cached per camera, viewport, step, and overlay state)
    let rp_arc = app.ui.v3.rp.clone();
    {
        let o = &*rp_arc;
        let done = sim.done;
        let hover_ops = crate::hoverlink::ids(ui.ctx());
        let v3_ops = &app.v3_data().ops;
        let v3_tools = &app.v3_data().tools;
        // a pen leaves ink: a line as wide as the pen, on the paper, as far as the replay has got
        let pen_dia: Vec<Option<(f64, Color32)>> = v3_ops.iter().map(|op| {
            if op.p.kind != putiacnc_core::opkind::OpKind::Draw { return None; }
            v3_tools.iter().find(|t| t.id == op.p.tool).map(|t| {
                let c = t.ink_rgb().unwrap_or(crate::toolmgr::DEFAULT_INK);
                (t.dia, Color32::from_rgb(c[0], c[1], c[2]))
            })
        }).collect();
        let ink_w = |at: [f32; 3], dia: f64| -> f32 {
            match (cam.p(at), cam.p([at[0] + dia as f32, at[1], at[2]])) { (Some(a), Some(b)) => a.distance(b).clamp(2.0, 40.0), _ => 1.6 }
        };
        let hot_ops: Vec<bool> = v3_ops.iter().map(|op| hover_ops.contains(&op.id)).collect();
        let ppp = ui.ctx().pixels_per_point();
        let cache_key = Toolpath3dMeshKey::new(
            &app.ui.v3,
            done,
            rect,
            ppp,
            dark,
            app.canvas.overlays.toolpath,
            app.canvas.overlays.rapids,
            &hot_ops,
            &sim.skip,
            &pen_dia,
        );
        let cache_id = egui::Id::new(("v3_toolpath_mesh", app.ui.v3.part));
        let cached: Arc<Cached3dToolpathMesh> = match ui.ctx().data(|d| d.get_temp::<Arc<Cached3dToolpathMesh>>(cache_id)) {
            Some(c) if c.key == cache_key => c,
            _ => {
                let mesh = build_3d_toolpath_mesh(
                    o,
                    done,
                    &cam,
                    ppp,
                    dark,
                    app.canvas.overlays.toolpath,
                    app.canvas.overlays.rapids,
                    &hot_ops,
                    &sim.skip,
                    &pen_dia,
                );
                let arc = Arc::new(Cached3dToolpathMesh { key: cache_key, mesh });
                ui.ctx().data_mut(|d| d.insert_temp(cache_id, Arc::clone(&arc)));
                arc
            }
        };
        if !cached.mesh.is_empty() {
            painter.add(Shape::mesh(cached.mesh.clone()));
        }
        // In-progress partial pen stroke for the single active move `done` (changes smoothly with `st.t` without invalidating the cached mesh).
        if (done > 0 || app.ui.v3.t > 0.0) && done < o.moves.len() {
            let m = &o.moves[done];
            if !sim.skip.get(m.op).copied().unwrap_or(false) {
                if let Some((dia, ink_col)) = pen_dia.get(m.op).copied().flatten() {
                    let sideways = (m.to[0] - m.from[0]).abs() + (m.to[1] - m.from[1]).abs() > 1e-9;
                    if m.cut && sideways {
                        let st = &app.ui.v3;
                        let start = if done > 0 { st.cum.get(done - 1).copied().unwrap_or(0.0) } else { 0.0 };
                        let progress = if m.dt > 1e-12 { ((st.t - start) / m.dt).clamp(0.0, 1.0) } else { 1.0 };
                        let end = [0, 1, 2].map(|k| (m.from[k] + (m.to[k] - m.from[k]) * progress) as f32);
                        let beg = [m.from[0] as f32, m.from[1] as f32, m.from[2] as f32];
                        if let (Some(a), Some(b)) = (cam.p(beg), cam.p(end)) {
                            let w = ink_w(beg, dia);
                            painter.line_segment([a, b], Stroke::new(w, ink_col));
                            painter.circle_filled(b, w / 2.0, ink_col);
                        }
                    }
                }
            }
        }
        // the steps of the G-code lines highlighted in the G-code tab (the event in progress, or the one clicked): drawn over the toolpath
        if let Some(r) = app.current_gcode_lines() {
            let st = &app.ui.v3;
            let (a, b) = (st.step_lines.partition_point(|&l| l < r.start), st.step_lines.partition_point(|&l| l < r.end));
            // amber with a dark edge: it stands out from every operation's colour, the wood and the cut
            let amber = Color32::from_rgb(0xff, 0xb3, 0x00);
            for m in o.moves.get(a..b).unwrap_or(&[]) {
                if sim.skip.get(m.op).copied().unwrap_or(false) { continue; }
                let (Some(p), Some(q)) = (cam.p([m.from[0] as f32, m.from[1] as f32, m.from[2] as f32]), cam.p([m.to[0] as f32, m.to[1] as f32, m.to[2] as f32])) else { continue };
                painter.line_segment([p, q], Stroke::new(6.0_f32, Color32::from_black_alpha(150)));
                painter.line_segment([p, q], Stroke::new(3.5_f32, amber));
            }
        }
        for i in (0..app.tp.state.checks.len()).filter(|&i| app.tp.state.checks.part(i) == Some(app.ui.v3.part)) {
            let Some(f) = app.tp.state.checks.get(i) else { continue };
            if f.mv.is_none() || f.op.is_some_and(|o| sim.skip.get(o).copied().unwrap_or(false)) { continue; }
            if let Some(a) = cam.p([f.at[0] as f32, f.at[1] as f32, f.at[2] as f32]) { crate::checkui::marker(&painter, a, app.ui.check_sel == Some(i), f.kind.title()); }
        }
        // the cutter: it glides along the move in progress, so rapids and plunges are not shown as jumps
        let st = &app.ui.v3;
        if (done > 0 || st.t > 0.0) && done < o.moves.len() {
            let m = &o.moves[done];
            let start = if done > 0 { st.cum.get(done - 1).copied().unwrap_or(0.0) } else { 0.0 };
            let f = if m.dt > 1e-12 { ((st.t - start) / m.dt).clamp(0.0, 1.0) } else { 1.0 };
            let tip: Vec<f32> = (0..3).map(|i| (m.from[i] + (m.to[i] - m.from[i]) * f) as f32).collect();
            // with the holder known the tool is drawn as long as it sticks out, and the holder above it
            let holder = putiacnc_core::checks::holder_of(app.v3_data(), m.op, m.which());
            let cutter_hit = contacts.iter().any(|(_, p)| *p == putiacnc_core::checks::Part::Cutter);
            let holder_hit = contacts.iter().any(|(_, p)| *p == putiacnc_core::checks::Part::Holder);
            if let Some(hd) = holder { draw_holder(&painter, &cam, [tip[0], tip[1], tip[2] + hd.stick as f32], hd.r as f32, holder_hit || cutter_hit); }
            let up = holder.map_or(30.0, |hd| hd.stick as f32);
            if let (Some(a), Some(b)) = (cam.p([tip[0], tip[1], tip[2]]), cam.p([tip[0], tip[1], tip[2] + up])) {
                let c = crate::theme::op_color(m.op, dark);
                let c = if cutter_hit { Color32::from_rgb(0xe0, 0x1b, 0x24) } else { c };
                // lighter while rapiding: the tool is not cutting
                let c = if m.cut { c } else { c.gamma_multiply(0.55) };
                // faded while the spindle is stopped (before it starts, during a pause, at the end)
                let on = match st.spindle.partition_point(|&(i, _)| i < done) { 0 => st.spindle.is_empty(), k => st.spindle[k - 1].1 };
                let c = if on { c } else { c.gamma_multiply(0.4) };
                // a dark edge, a white halo and the operation colour: readable on wood, metal, foam and the toolpath lines
                painter.line_segment([a, b], Stroke::new(9.0_f32, Color32::from_black_alpha(if m.cut { 130 } else { 80 })));
                painter.line_segment([a, b], Stroke::new(7.0_f32, Color32::WHITE));
                painter.line_segment([a, b], Stroke::new(4.0_f32, c));
                painter.circle_filled(a, 7.0, Color32::from_black_alpha(if m.cut { 130 } else { 80 }));
                painter.circle_filled(a, 6.0, Color32::WHITE);
                painter.circle_filled(a, 4.0, c);
            }
        }
    }

    // where the playback line ends, for the reminder under it
    let mut label_bottom = rect.top();
    // which operation and pass the replay is on. Retracts and rapids carry no pass, so the last real pass is kept; and at high
    // speed the label changes at most a few times a second and its box keeps one width, so it does not flicker
    if let (o, Some(sim)) = (&*rp_arc, app.ui.v3.sim.as_ref()) {
        let mut cur = sim.done.saturating_sub(1).min(o.moves.len().saturating_sub(1));
        while cur > 0 && sim.skip.get(o.moves[cur].op).copied().unwrap_or(false) { cur -= 1; }
        if let Some(m) = o.moves.get(cur) {
            let pass = o.moves[..=cur].iter().rev().take_while(|x| x.op == m.op).find(|x| x.pass > 0).map_or(0, |x| x.pass);
            let passes = o.moves.iter().filter(|x| x.op == m.op).map(|x| x.pass).max().unwrap_or(0);
            let name = app.doc.data().ops.get(m.op).map(crate::panels::operation_name).unwrap_or_default();
            // the Z the pass cuts down to, as the G-code writes it (a ramp reaches it by the end of the pass)
            let imp = app.ui.imperial;
            let zfmt = |z: f64| if imp { format!("{:.4} in", z / 25.4) } else { format!("{:.3} mm", z) };
            // lowest Z of each pass of this operation, worked out once per output
            let cid = egui::Id::new(("v3_pass_z", m.op, app.ui.v3.gen));
            let lows: std::sync::Arc<Vec<f64>> = ui.data(|d| d.get_temp(cid)).unwrap_or_else(|| {
                let mut v = vec![f64::INFINITY; passes + 1];
                for x in o.moves.iter().filter(|x| x.op == m.op && x.cut && x.pass > 0 && x.pass <= passes) { v[x.pass] = v[x.pass].min(x.from[2]).min(x.to[2]); }
                let v = std::sync::Arc::new(v);
                ui.data_mut(|d| d.insert_temp(cid, v.clone()));
                v
            });
            let zof = |_op: usize, pass: usize| -> Option<f64> { lows.get(pass).copied().filter(|z| z.is_finite()) };
            let fmt = |op: usize, pass: usize, lap: bool| if pass > 0 && passes > 0 {
                let what = if lap { tr("Levelling lap").to_string() } else { tr_f("Pass {pass} of {passes}", &[("pass", &pass), ("passes", &passes)]) };
                match zof(op, pass) { Some(z) => tr_f("Operation {n} · {name}  ·  {what}  ·  to Z {z}", &[("n", &(op + 1)), ("name", &name), ("what", &what), ("z", &zfmt(z))]), None => tr_f("Operation {n} · {name}  ·  {what}", &[("n", &(op + 1)), ("name", &name), ("what", &what)]) }
            } else { tr_f("Operation {n} · {name}", &[("n", &(op + 1)), ("name", &name)]) };
            let lap = m.lap && m.cut;
            let hid = egui::Id::new("v3_label");
            let now = ui.input(|i| i.time);
            let (mut shown, since): ((usize, usize, bool), f64) = ui.data(|d| d.get_temp(hid)).unwrap_or(((m.op, pass, lap), -1.0));
            let mut since = since;
            if shown != (m.op, pass, lap) {
                if now - since > 0.3 || shown.0 != m.op && now - since > 0.1 { shown = (m.op, pass, lap); since = now; }
                // HUD label debounce: wait briefly before swapping pass/op text during fast playback.
                else { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }
            }
            ui.data_mut(|d| d.insert_temp(hid, (shown, since)));
            let widest = {
                let low = (1..=passes).filter_map(|p| zof(m.op, p)).fold(f64::INFINITY, f64::min);
                // the widest text this operation can show: every digit as an 8
                let what = tr_f("Pass {pass} of {passes}", &[("pass", &"8".repeat(passes.max(1).to_string().len())), ("passes", &passes)]);
                if low.is_finite() { tr_f("Operation {n} · {name}  ·  {what}  ·  to Z {z}", &[("n", &(m.op + 1)), ("name", &name), ("what", &what), ("z", &zfmt(low).replace(|c: char| c.is_ascii_digit(), "8"))]) }
                else { tr_f("Operation {n} · {name}  ·  {what}", &[("n", &(m.op + 1)), ("name", &name), ("what", &what)]) }
            };
            // no wider than the room left of the view cube: in a narrow view the line wraps instead of running under it
            let max_w = (rect.width() - 20.0 - 18.0 - 150.0).max(140.0);
            let wg = painter.layout(widest, FontId::proportional(13.0), Color32::WHITE, max_w);
            let g = painter.layout(fmt(shown.0, shown.1, shown.2), FontId::proportional(13.0), Color32::WHITE, max_w);
            let r = Rect::from_min_size(rect.left_top() + Vec2::new(10.0, 10.0), Vec2::new(wg.size().x.max(g.size().x), g.size().y) + Vec2::new(18.0, 10.0));
            painter.rect_filled(r, 6.0, Color32::from_black_alpha(150));
            painter.galley(r.min + Vec2::new(9.0, 5.0), g, Color32::WHITE);
            label_bottom = r.bottom();
        }
    }

    // what the program is doing when it is not cutting: a stop for the operator, or the wait for the spindle
    {
        let st = &app.ui.v3;
        let step = st.cum.partition_point(|&c| c <= st.t + 1e-12).min(rp_arc.moves.len().saturating_sub(1));
        let stop = st.stops.iter().find(|s| (s.0 - st.t).abs() < 1e-9 && !st.playing).map(|s| s.1.clone());
        let touch = contacts.first().map(|(ci, p)| {
            let n = ci + 1;
            (if *p == putiacnc_core::checks::Part::Holder { tr_f("The tool holder runs into Clamp {n}", &[("n", &n)]) } else { tr_f("The tool runs into Clamp {n}", &[("n", &n)]) }, tr("Move the clamp, raise the safe height or use a longer tool.").to_string(), 2u8)
        });
        let msg = match (stop, rp_arc.info.get(step).map(|i| &i.kind)) {
            (Some(m), _) => Some((tr_f("Paused: {m}", &[("m", &m)]), tr("Press Play to continue").to_string(), 1u8)),
            _ if touch.is_some() => touch,
            (None, Some(putiacnc_core::replay::Kind::Wait(s))) if st.playing || st.t > 0.0 => Some((tr_f("Waiting {s} s for the spindle to reach speed", &[("s", &s)]), String::new(), 0u8)),
            _ => None,
        };
        if let Some((a, b, amber)) = msg {
            let font = FontId::proportional(13.0);
            let g1 = painter.layout(a, font.clone(), Color32::WHITE, (rect.width() - 80.0).max(120.0));
            let g2 = (!b.is_empty()).then(|| painter.layout_no_wrap(b, FontId::proportional(12.0), Color32::from_white_alpha(200)));
            let w = g1.size().x.max(g2.as_ref().map_or(0.0, |g| g.size().x)) + 24.0;
            let h = g1.size().y + g2.as_ref().map_or(0.0, |g| g.size().y + 2.0) + 14.0;
            let r = Rect::from_center_size(Pos2::new(rect.center().x, rect.bottom().min(above_hint + 34.0) - 70.0 - h / 2.0), Vec2::new(w, h));
            painter.rect_filled(r, 8.0, match amber { 2 => Color32::from_rgba_unmultiplied(170, 25, 30, 230), 1 => Color32::from_rgba_unmultiplied(150, 100, 0, 225), _ => Color32::from_black_alpha(170) });
            let y2 = r.min.y + 7.0 + g1.size().y + 2.0;
            painter.galley(Pos2::new(r.center().x - g1.size().x / 2.0, r.min.y + 7.0), g1, Color32::WHITE);
            if let Some(g) = g2 { painter.galley(Pos2::new(r.center().x - g.size().x / 2.0, y2), g, Color32::WHITE); }
        }
    }

    // a reminder that part of the job is left out of the picture, with a way back
    // (under the playback line, which can take two lines in a narrow view)
    let n_hid = app.ui.v3.hid.iter().filter(|&&h| h).count();
    if n_hid > 0 {
        let text = if app.canvas.solo_op.is_some() {tr("Exit Solo").to_string()} else {putiacnc_core::i18n::tr_n(n_hid as u64, "{n} operation hidden · Show all", "{n} operations hidden · Show all")};
        let g = painter.layout_no_wrap(text, FontId::proportional(12.5), Color32::WHITE);
        let r = Rect::from_min_size(Pos2::new(rect.left() + 10.0, (rect.top() + 50.0).max(label_bottom + 8.0)), g.size() + Vec2::new(18.0, 8.0));
        let resp = ui.interact(r, ui.id().with("v3_show_all"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        painter.rect_filled(r, 6.0, Color32::from_black_alpha(if resp.hovered() { 200 } else { 150 }));
        painter.galley(r.min + Vec2::new(9.0, 4.0), g, Color32::WHITE);
        if resp.clicked() {
            if app.canvas.solo_op.is_some() { app.canvas.solo_op = None; }
            else { app.doc.set_hidden_ops(vec![]); }
        }
    }
    if app.ui.v3.catching_up {
        let total = rp_arc.moves.len().max(1);
        let pct = (app.ui.v3.sim.as_ref().map_or(0, |s| s.done) * 100 / total).min(99);
        let r = Rect::from_center_size(rect.center(), Vec2::new(240.0, 44.0));
        painter.rect_filled(r, 8.0, Color32::from_black_alpha(170));
        let c = r.left_center() + Vec2::new(26.0, 0.0);
        let a = ui.input(|i| i.time) as f32 * 6.0;
        let pts: Vec<Pos2> = (0..=18).map(|k| { let t = a + k as f32 * 0.2; c + Vec2::new(t.cos(), t.sin()) * 9.0 }).collect();
        painter.add(Shape::line(pts, Stroke::new(2.5_f32, Color32::WHITE)));
        painter.text(c + Vec2::new(24.0, 0.0), egui::Align2::LEFT_CENTER, tr_f("Preparing 3D preview… {pct}%", &[("pct", &pct)]), FontId::proportional(13.0), Color32::WHITE);
    }
    if let Some(e) = &app.tp.state.gen_error {
        // framed like the message bars: the panel colour, the error icon, and the same softer red (plain red on the dark canvas is hard to read)
        let col = crate::msg::colour(crate::app::Level::Error, dark);
        let g = painter.layout(e.clone(), FontId::proportional(13.0), col, (rect.width() - 24.0 - 44.0 - 150.0).max(100.0));
        let r = Rect::from_min_size(rect.left_top() + Vec2::new(12.0, 10.0), g.size() + Vec2::new(44.0, 20.0));
        painter.rect_filled(r, 8.0, app.ui.theme.header());
        painter.rect_stroke(r, 8.0, Stroke::new(1.0_f32, col.gamma_multiply(0.55)));
        let c = Pos2::new(r.left() + 20.0, r.top() + 10.0 + 9.0);
        painter.circle_filled(c, 8.0, col);
        painter.line_segment([c + Vec2::new(0.0, -3.5), c + Vec2::new(0.0, 1.0)], Stroke::new(1.8_f32, Color32::WHITE));
        painter.circle_filled(c + Vec2::new(0.0, 4.0), 1.1, Color32::WHITE);
        painter.galley(r.left_top() + Vec2::new(36.0, 10.0), g, col);
    } else if rp_arc.moves.is_empty() {
        painter.text(rect.center_top() + Vec2::new(0.0, 14.0), egui::Align2::CENTER_TOP, tr("No toolpaths yet: add an operation to preview the cut"), FontId::proportional(13.0), ui.visuals().weak_text_color());
    }
}

// ---------------------------------------------------------------------------------------------
// Pre-tessellated 3D toolpath mesh cache (avoids re-projecting & re-tessellating every idle frame)

#[derive(Clone, PartialEq, Eq)]
struct Toolpath3dMeshKey {
    v3_gen: u64,
    part: usize,
    done: usize,
    yaw_bits: u32,
    pitch_bits: u32,
    dist_bits: u32,
    target_bits: [u32; 3],
    ortho: bool,
    back_bits: u32,
    rect_bits: [u32; 4],
    ppp_bits: u32,
    dark: bool,
    show_toolpath: bool,
    show_rapids: bool,
    hover_hash: u64,
    skip_hash: u64,
    pen_hash: u64,
}

impl Toolpath3dMeshKey {
    #[allow(clippy::too_many_arguments)] // Cache key bundling all visual dependencies of the 3D toolpath mesh
    fn new(
        st: &State,
        done: usize,
        rect: Rect,
        ppp: f32,
        dark: bool,
        show_toolpath: bool,
        show_rapids: bool,
        hot_ops: &[bool],
        skip: &[bool],
        pen_dia: &[Option<(f64, Color32)>],
    ) -> Self {
        use std::hash::{Hash, Hasher};
        let hash_bools = |xs: &[bool]| -> u64 {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            xs.hash(&mut h);
            h.finish()
        };
        let pen_hash = {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            pen_dia.len().hash(&mut h);
            for p in pen_dia {
                p.map(|(d, c)| (d.to_bits(), c)).hash(&mut h);
            }
            h.finish()
        };
        Self {
            v3_gen: st.gen,
            part: st.part,
            done,
            yaw_bits: st.yaw.to_bits(),
            pitch_bits: st.pitch.to_bits(),
            dist_bits: st.dist.to_bits(),
            target_bits: [
                st.target[0].to_bits(),
                st.target[1].to_bits(),
                st.target[2].to_bits(),
            ],
            ortho: st.ortho,
            back_bits: st.back.to_bits(),
            rect_bits: [
                rect.min.x.to_bits(),
                rect.min.y.to_bits(),
                rect.max.x.to_bits(),
                rect.max.y.to_bits(),
            ],
            ppp_bits: ppp.to_bits(),
            dark,
            show_toolpath,
            show_rapids,
            hover_hash: hash_bools(hot_ops),
            skip_hash: hash_bools(skip),
            pen_hash,
        }
    }
}

#[derive(Clone)]
struct Cached3dToolpathMesh {
    key: Toolpath3dMeshKey,
    mesh: egui::Mesh,
}

#[allow(clippy::too_many_arguments)] // Pre-tessellated 3D toolpath mesh builder taking replay, camera, and style state
fn build_3d_toolpath_mesh(
    o: &Replay,
    done: usize,
    cam: &Cam,
    ppp: f32,
    dark: bool,
    show_toolpath: bool,
    show_rapids: bool,
    hot_ops: &[bool],
    skip: &[bool],
    pen_dia: &[Option<(f64, Color32)>],
) -> egui::Mesh {
    if o.moves.is_empty() {
        return egui::Mesh::default();
    }
    let mut tess = egui::epaint::Tessellator::new(
        ppp,
        egui::epaint::TessellationOptions {
            feathering: o.moves.len() <= 20_000,
            ..Default::default()
        },
        [1, 1],
        vec![],
    );
    let mut mesh = egui::Mesh::default();
    let mut run_path = egui::epaint::PathShape::line(Vec::with_capacity(256), Stroke::NONE);
    let mut seg_path = egui::epaint::PathShape::line(Vec::with_capacity(2), Stroke::NONE);
    let mut run_key: Option<(usize, bool)> = None;

    let flush = |tess: &mut egui::epaint::Tessellator,
                 mesh: &mut egui::Mesh,
                 run_path: &mut egui::epaint::PathShape,
                 key: Option<(usize, bool)>| {
        if run_path.points.len() >= 2 {
            if let Some((op, executed)) = key {
                let c = crate::theme::op_color(op, dark);
                let hot = hot_ops.get(op).copied().unwrap_or(false);
                let (c, wd) = if hot {
                    (c, 2.8_f32)
                } else if executed {
                    (c, 1.6_f32)
                } else {
                    (c.gamma_multiply(0.35), 1.0_f32)
                };
                run_path.stroke = Stroke::new(wd, c);
                tess.tessellate_path(run_path, mesh);
            }
        }
        run_path.points.clear();
    };

    let ink_w = |at: [f32; 3], dia: f64| -> f32 {
        match (cam.p(at), cam.p([at[0] + dia as f32, at[1], at[2]])) {
            (Some(a), Some(b)) => a.distance(b).clamp(2.0, 40.0),
            _ => 1.6,
        }
    };

    for (i, m) in o.moves.iter().enumerate() {
        if skip.get(m.op).copied().unwrap_or(false) {
            flush(&mut tess, &mut mesh, &mut run_path, run_key);
            run_key = None;
            continue;
        }
        let executed = i < done;
        if let Some((dia, ink_col)) = pen_dia.get(m.op).copied().flatten() {
            let sideways = (m.to[0] - m.from[0]).abs() + (m.to[1] - m.from[1]).abs() > 1e-9;
            if m.cut && sideways && executed {
                let beg = [m.from[0] as f32, m.from[1] as f32, m.from[2] as f32];
                let end = [m.to[0] as f32, m.to[1] as f32, m.to[2] as f32];
                if let (Some(a), Some(b)) = (cam.p(beg), cam.p(end)) {
                    let w = ink_w(beg, dia);
                    seg_path.points.clear();
                    seg_path.points.push(a);
                    seg_path.points.push(b);
                    seg_path.stroke = Stroke::new(w, ink_col);
                    tess.tessellate_path(&seg_path, &mut mesh);
                    tess.tessellate_circle(
                        egui::epaint::CircleShape::filled(b, w / 2.0, ink_col),
                        &mut mesh,
                    );
                }
            }
            if m.cut && executed {
                flush(&mut tess, &mut mesh, &mut run_path, run_key);
                run_key = None;
                continue;
            }
        }
        if !m.cut {
            flush(&mut tess, &mut mesh, &mut run_path, run_key);
            run_key = None;
            if show_rapids {
                if let (Some(a), Some(b)) = (
                    cam.p([m.from[0] as f32, m.from[1] as f32, m.from[2] as f32]),
                    cam.p([m.to[0] as f32, m.to[1] as f32, m.to[2] as f32]),
                ) {
                    seg_path.points.clear();
                    seg_path.points.push(a);
                    seg_path.points.push(b);
                    seg_path.stroke = Stroke::new(
                        1.0_f32,
                        Color32::from_rgba_unmultiplied(160, 160, 160, if executed { 150 } else { 50 }),
                    );
                    tess.tessellate_path(&seg_path, &mut mesh);
                }
            }
            continue;
        }
        if !show_toolpath {
            flush(&mut tess, &mut mesh, &mut run_path, run_key);
            run_key = None;
            continue;
        }
        let key = (m.op, executed);
        if run_key != Some(key) {
            flush(&mut tess, &mut mesh, &mut run_path, run_key);
            run_key = Some(key);
        }
        let (Some(a), Some(b)) = (
            cam.p([m.from[0] as f32, m.from[1] as f32, m.from[2] as f32]),
            cam.p([m.to[0] as f32, m.to[1] as f32, m.to[2] as f32]),
        ) else {
            flush(&mut tess, &mut mesh, &mut run_path, run_key);
            continue;
        };
        if run_path.points.is_empty() {
            run_path.points.push(a);
        }
        run_path.points.push(b);
    }
    flush(&mut tess, &mut mesh, &mut run_path, run_key);
    mesh
}

// ---------------------------------------------------------------------------------------------
// GPU renderer: a full-screen pass that ray-marches the height texture, so walls and floors are
// shaded per pixel at the simulation's resolution instead of through a coarse mesh.

#[derive(Default)]
pub struct GlRes {
    prog: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    tex: Option<glow::Texture>,
    dims: (usize, usize),
    tried: bool,
    pub ok: bool,
}

#[derive(Clone, Copy)]
pub struct Uniforms {
    eye: V3, f: V3, r: V3, u: V3, tanh: f32, ortho: f32, bx: V3, cell: f32, n: [i32; 2], wood: V3, floor: V3, side: V3, grain: f32, rings: f32, brush: f32,
}

const VS: &str = "void main(){ vec2 p = vec2(float(gl_VertexID & 1) * 2.0 - 1.0, float(gl_VertexID >> 1) * 2.0 - 1.0); gl_Position = vec4(p, 0.0, 1.0); }";

const FS: &str = r#"
uniform sampler2D u_h;
uniform vec3 u_eye, u_f, u_r, u_u;
uniform vec2 u_org, u_res;
uniform float u_tanh, u_cell, u_ortho;
uniform vec3 u_box, u_wood, u_floor, u_side;
uniform float u_grain, u_rings, u_brush;
uniform ivec2 u_n;
out vec4 o;

float Hc(int i, int j) { return texelFetch(u_h, ivec2(clamp(i, 0, u_n.x - 1), clamp(j, 0, u_n.y - 1)), 0).r; }
float H(vec2 p) {
    vec2 g = p / u_cell; vec2 f = floor(g); vec2 a = g - f; int i = int(f.x), j = int(f.y);
    return mix(mix(Hc(i, j), Hc(i + 1, j), a.x), mix(Hc(i, j + 1), Hc(i + 1, j + 1), a.x), a.y);
}
const vec3 L = vec3(-0.45, -0.55, 0.75) / 1.0;

float hash3(vec3 q) { q = fract(q * 0.3183099 + vec3(0.71, 0.113, 0.419)); q *= 17.0; return fract(q.x * q.y * q.z * (q.x + q.y + q.z)); }
// speckle for foam: pores of about half a millimetre plus coarser blotches
float grain(vec3 p) { return 0.65 * (hash3(floor(p / 0.5)) - 0.5) + 0.35 * (hash3(floor(p / 2.0) + 7.0) - 0.5); }

// stylised wood: soft wavy growth lines running along X, plus long thin fibres
float wood(vec3 p) {
    float w = p.y * 0.55 + 2.2 * sin(p.x * 0.021 + p.y * 0.07) + 0.8 * sin(p.x * 0.067 - p.y * 0.11);
    float lines = sin(w * 2.1 + 0.9 * sin(p.x * 0.05 + w));
    float fibre = hash3(vec3(floor(p.x / 9.0), floor(p.y * 2.2), floor(p.z * 2.2))) - 0.5;
    return 0.65 * lines + 0.35 * fibre;
}

// brushed metal: very fine streaks along X, some of them longer than others
float brushed(vec3 p) {
    float fine = hash3(vec3(floor(p.x / 14.0), floor(p.y * 14.0), floor(p.z * 14.0))) - 0.5;
    float broad = hash3(vec3(floor(p.x / 60.0) + 3.0, floor(p.y * 3.0), floor(p.z * 3.0))) - 0.5;
    return 0.7 * fine + 0.3 * broad;
}

// returns colour in rgb, coverage in a
vec4 shade(vec2 pix) {
    vec2 ndc = pix / u_res * 2.0 - 1.0;
    vec3 d = normalize(u_f + u_r * (ndc.x * u_tanh * u_res.x / u_res.y) + u_u * (ndc.y * u_tanh));
    vec3 ro = u_eye;
    if (u_ortho > 0.0) { d = u_f; ro = u_eye + u_r * (ndc.x * u_ortho * u_res.x / u_res.y) + u_u * (ndc.y * u_ortho); }
    vec3 bmin = vec3(0.0, 0.0, -u_box.z), bmax = vec3(u_box.x, u_box.y, 0.0);
    vec3 inv = 1.0 / (d + vec3(1e-9));
    vec3 a = (bmin - ro) * inv, b = (bmax - ro) * inv;
    vec3 tn = min(a, b), tf = max(a, b);
    float tin = max(max(tn.x, tn.y), tn.z), tout = min(min(tf.x, tf.y), tf.z);
    if (tout <= max(tin, 0.0)) return vec4(0.0);
    vec3 fn = vec3(0.0);
    if (tin == tn.x) fn = vec3(-sign(d.x), 0.0, 0.0); else if (tin == tn.y) fn = vec3(0.0, -sign(d.y), 0.0); else fn = vec3(0.0, 0.0, -sign(d.z));
    float t = tin; vec3 p = ro + d * t;
    bool hit = false, face = false;
    if (p.z <= H(p.xy) + 1e-4) { hit = true; face = fn.z == 0.0; }
    else {
        float prev = t;
        for (int i = 0; i < 1200; i++) {
            float st = u_cell * 0.6 * (1.0 + (t - tin) * 0.004);
            t += st;
            bool last = false;
            if (t > tout) { t = tout; last = true; }
            p = ro + d * t;
            if (p.z <= H(p.xy)) {
                float lo = prev, hi = t;
                for (int k = 0; k < 7; k++) { float m = 0.5 * (lo + hi); vec3 q = ro + d * m; if (q.z <= H(q.xy)) hi = m; else lo = m; }
                t = hi; p = ro + d * t; hit = true; break;
            }
            if (last) break;
            prev = t;
        }
    }
    if (!hit) return vec4(0.0);
    vec3 Ln = normalize(L);
    float flat_ = 0.45 + 0.55 * Ln.z;
    vec3 c;
    if (face) {
        c = u_side * (0.55 + 0.45 * max(dot(fn, Ln), 0.0));
        // darker towards the bottom edge, like a real cross-section
        c *= 1.0 - 0.18 * clamp(-p.z / u_box.z, 0.0, 1.0);
    } else {
        float e = u_cell * 2.2;
        float gx = (H(p.xy + vec2(e, 0.0)) - H(p.xy - vec2(e, 0.0))) / (2.0 * e);
        float gy = (H(p.xy + vec2(0.0, e)) - H(p.xy - vec2(0.0, e))) / (2.0 * e);
        vec3 n = normalize(vec3(-gx, -gy, 1.0));
        float k = (0.45 + 0.55 * max(dot(n, Ln), 0.0)) / flat_;
        k *= 1.0 - 0.32 * clamp(-p.z / u_box.z, 0.0, 1.0);
        bool through = H(p.xy) <= -u_box.z + 1e-3;
        c = (through ? u_floor : u_wood) * k;
    }
    if (u_grain > 0.0) c *= 1.0 + u_grain * 0.28 * grain(p);
    if (u_brush > 0.0 && (face || H(p.xy) > -u_box.z + 1e-3)) c *= 1.0 + u_brush * 0.05 * brushed(face ? vec3(p.x, p.y + p.z * 1.4, p.z) : p);
    if (u_rings > 0.0 && (face || H(p.xy) > -u_box.z + 1e-3)) c *= 1.0 + u_rings * 0.075 * wood(face ? vec3(p.x, p.y + p.z * 1.4, p.z) : p);
    return vec4(c, 1.0);
}

void main() {
    vec2 pix = gl_FragCoord.xy - u_org;
    vec2 offs[4] = vec2[4](vec2(-0.125, -0.375), vec2(0.375, -0.125), vec2(0.125, 0.375), vec2(-0.375, 0.125));
    vec4 acc = vec4(0.0);
    for (int s = 0; s < 4; s++) {
        vec4 r = shade(pix + offs[s]);
        acc += vec4(r.rgb * r.a, r.a);
    }
    acc *= 0.25;
    if (acc.a <= 0.0) discard;
    o = vec4(min(acc.rgb, vec3(1.0)), acc.a);
}
"#;

fn build(gl: &glow::Context, sv: eframe::egui_glow::ShaderVersion) -> Result<(glow::Program, glow::VertexArray), String> {
    unsafe {
        let head = format!("{}{}", sv.version_declaration(), if sv.is_embedded() { "precision highp float;\nprecision highp int;\nprecision highp sampler2D;\n" } else { "" });
        let mk = |kind: u32, src: &str| -> Result<glow::Shader, String> {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{head}{src}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) { return Err(gl.get_shader_info_log(s)); }
            Ok(s)
        };
        let vs = mk(glow::VERTEX_SHADER, VS)?;
        let fs = mk(glow::FRAGMENT_SHADER, FS)?;
        let p = gl.create_program()?;
        gl.attach_shader(p, vs); gl.attach_shader(p, fs);
        gl.link_program(p);
        if !gl.get_program_link_status(p) { return Err(gl.get_program_info_log(p)); }
        gl.delete_shader(vs); gl.delete_shader(fs);
        let vao = gl.create_vertex_array()?;
        Ok((p, vao))
    }
}

/// Issue a tiny draw after the first frame. Some drivers specialize the shader on its first draw, even after it is linked.
/// The ray points away from the dummy stock, so this paints no visible pixels.
pub fn warm_gl(ui: &Ui, app: &App) -> bool {
    if cfg!(test) || app.ui.v3.glres.lock().is_ok_and(|r| r.tried) { return true; }
    let ctx = ui.ctx().clone();
    if ctx.frame_nr() == 0 {
        ctx.request_repaint();
        return false;
    }
    let rect = Rect::from_min_size(ui.max_rect().min, Vec2::splat(1.0));
    let glres = app.ui.v3.glres.clone();
    ui.painter().add(egui::PaintCallback {
        rect,
        callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |info, painter| {
            let pending = PendingHeightmap::new(Some((1, 1, vec![0.0])));
            let u = Uniforms {
                eye: [2.0, 0.5, 0.0], f: [1.0, 0.0, 0.0], r: [0.0, 1.0, 0.0], u: [0.0, 0.0, 1.0],
                tanh: 0.3, ortho: 0.0, bx: [1.0; 3], cell: 1.0, n: [1, 1],
                wood: [0.0; 3], side: [0.0; 3], floor: [0.0; 3], grain: 0.0, rings: 0.0, brush: 0.0,
            };
            draw_gl(&glres, &pending, &u, &info, painter);
            ctx.request_repaint();
        })),
    });
    false
}

fn compile(r: &mut GlRes, gl: &glow::Context) {
    if !r.tried {
        r.tried = true;
        let sv = eframe::egui_glow::ShaderVersion::get(gl);
        if sv.is_new_shader_interface() {
            match build(gl, sv) {
                Ok((p, v)) => { r.prog = Some(p); r.vao = Some(v); r.ok = true; }
                Err(e) => eprintln!("3D preview shader failed: {e}"),
            }
        } else { eprintln!("3D preview needs OpenGL 3.1 or newer"); }
    }
}

fn draw_gl(res: &std::sync::Mutex<GlRes>, pending: &PendingHeightmap, u: &Uniforms, info: &egui::PaintCallbackInfo, painter: &eframe::egui_glow::Painter) {
    let gl: &glow::Context = painter.gl();
    let mut r = res.lock().unwrap_or_else(|e| e.into_inner());
    compile(&mut r, gl);
    if !r.ok { return; }
    unsafe {
        gl.active_texture(glow::TEXTURE1);
        if r.tex.is_none() { r.tex = gl.create_texture().ok(); }
        gl.bind_texture(glow::TEXTURE_2D, r.tex);
        if let Some((nx, ny, z)) = pending.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let bytes = std::slice::from_raw_parts(z.as_ptr() as *const u8, z.len() * 4);
            if r.dims != (nx, ny) {
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R32F as i32, nx as i32, ny as i32, 0, glow::RED, glow::FLOAT, Some(bytes));
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
                r.dims = (nx, ny);
            } else {
                gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, nx as i32, ny as i32, glow::RED, glow::FLOAT, glow::PixelUnpackData::Slice(bytes));
            }
        }
        if r.dims == (0, 0) { gl.active_texture(glow::TEXTURE0); return; }
        let vp = info.viewport_in_pixels();
        let Some(prog) = r.prog else { gl.active_texture(glow::TEXTURE0); return; };
        gl.use_program(Some(prog));
        let loc = |n: &str| gl.get_uniform_location(prog, n);
        gl.uniform_1_i32(loc("u_h").as_ref(), 1);
        gl.uniform_3_f32_slice(loc("u_eye").as_ref(), &u.eye);
        gl.uniform_3_f32_slice(loc("u_f").as_ref(), &u.f);
        gl.uniform_3_f32_slice(loc("u_r").as_ref(), &u.r);
        gl.uniform_3_f32_slice(loc("u_u").as_ref(), &u.u);
        gl.uniform_2_f32(loc("u_org").as_ref(), vp.left_px as f32, vp.from_bottom_px as f32);
        gl.uniform_2_f32(loc("u_res").as_ref(), vp.width_px as f32, vp.height_px as f32);
        gl.uniform_1_f32(loc("u_tanh").as_ref(), u.tanh);
        gl.uniform_1_f32(loc("u_ortho").as_ref(), u.ortho);
        gl.uniform_1_f32(loc("u_cell").as_ref(), u.cell);
        gl.uniform_3_f32_slice(loc("u_box").as_ref(), &u.bx);
        gl.uniform_3_f32_slice(loc("u_wood").as_ref(), &u.wood);
        gl.uniform_3_f32_slice(loc("u_floor").as_ref(), &u.floor);
        gl.uniform_3_f32_slice(loc("u_side").as_ref(), &u.side);
        gl.uniform_1_f32(loc("u_grain").as_ref(), u.grain);
        gl.uniform_1_f32(loc("u_rings").as_ref(), u.rings);
        gl.uniform_1_f32(loc("u_brush").as_ref(), u.brush);
        gl.uniform_2_i32(loc("u_n").as_ref(), u.n[0], u.n[1]);
        gl.bind_vertex_array(r.vao);
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        gl.bind_vertex_array(None);
        gl.use_program(None);
        gl.active_texture(glow::TEXTURE0);
    }
}


/// The tool tip's place now: the move in progress, at the point the cutter has got to.
struct ToolNow { op: usize, which: usize, tip: [f64; 3] }

fn tool_now(app: &App) -> Option<ToolNow> {
    let (st, o) = (&app.ui.v3, &*app.ui.v3.rp);
    let done = st.sim.as_ref()?.done;
    if !(done > 0 || st.t > 0.0) || done >= o.moves.len() { return None; }
    let m = &o.moves[done];
    let start = if done > 0 { st.cum.get(done - 1).copied().unwrap_or(0.0) } else { 0.0 };
    let f = if m.dt > 1e-12 { ((st.t - start) / m.dt).clamp(0.0, 1.0) } else { 1.0 };
    let tip = [0, 1, 2].map(|i| m.from[i] + (m.to[i] - m.from[i]) * f);
    Some(ToolNow { op: m.op, which: m.which(), tip })
}

/// The tool holder as a short cylinder whose underside is at `base`: translucent sides, a ring at each end. Red when it is in the way.
fn draw_holder(painter: &egui::Painter, cam: &Cam, base: [f32; 3], r: f32, hit: bool) {
    const N: usize = 28;
    let height = (r * 2.0).clamp(12.0, 40.0);
    let ring = |z: f32| -> Vec<Option<Pos2>> { (0..N).map(|i| { let a = i as f32 / N as f32 * std::f32::consts::TAU; cam.p([base[0] + r * a.cos(), base[1] + r * a.sin(), z]) }).collect() };
    let (lo, hi) = (ring(base[2]), ring(base[2] + height));
    let (fill, edge) = if hit { (Color32::from_rgba_unmultiplied(0xe0, 0x1b, 0x24, 70), Color32::from_rgb(0xe0, 0x1b, 0x24)) } else { (Color32::from_rgba_unmultiplied(130, 135, 150, 55), Color32::from_rgba_unmultiplied(90, 95, 110, 210)) };
    for i in 0..N {
        let j = (i + 1) % N;
        if let (Some(a), Some(b), Some(c), Some(d)) = (lo[i], lo[j], hi[j], hi[i]) { painter.add(Shape::convex_polygon(vec![a, b, c, d], fill, Stroke::NONE)); }
    }
    for pts in [&lo, &hi] {
        let v: Vec<Pos2> = pts.iter().flatten().copied().collect();
        if v.len() == N { painter.add(Shape::closed_line(v, Stroke::new(1.4_f32, edge))); }
    }
    for i in (0..N).step_by(N / 4) { if let (Some(a), Some(b)) = (lo[i], hi[i]) { painter.line_segment([a, b], Stroke::new(1.0_f32, edge)); } }
}

#[cfg(test)]
mod camera_tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_projected_point_under_the_cursor() {
        let rect = Rect::from_min_size(Pos2::new(700.0, 40.0), Vec2::new(520.0, 680.0));
        let point = [40.0, 25.0, -6.0];
        for ortho in [false, true] {
            let mut st = State { ortho, ..Default::default() };
            let cursor = Cam::new(&st, rect).p(point).unwrap();
            assert!(rect.contains(cursor) && cursor.distance(rect.center()) > 10.0);
            for distance in [210.0, 400.0] {
                zoom_at(&mut st, rect, cursor, distance);
                assert_eq!(st.dist, distance);
                let projected = Cam::new(&st, rect).p(point).unwrap();
                assert!(projected.distance(cursor) < 0.01, "ortho={ortho}: {projected:?} vs {cursor:?}");
            }
        }
    }
}

#[cfg(test)]
mod split_layout_tests {
    use super::*;
    #[test]
    fn both_split_orientations_render_and_keep_their_preference() {
        for vertical in [false,true] {
            let mut a = App::new(None); a.ui.step = crate::app::Step::Operations; a.ui.ops_split = true; a.ui.prefs.split_vertical = vertical;
            let ctx = egui::Context::default();
            for n in 0..4 { let _ = ctx.run(egui::RawInput { screen_rect:Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0,1000.0))), time:Some(n as f64 * 0.1), ..Default::default() }, |ctx| a.ui_frame(ctx)); }
            let r = a.canvas.split_rect.expect("3D has a separate panel");
            if vertical { assert!(r.width()>r.height(),"{r:?}"); } else { assert!(r.height()>r.width(),"{r:?}"); }
            assert_eq!(a.ui.prefs.split_vertical,vertical);
        }
    }
}

#[cfg(test)]
mod solo_tests {
    use super::*;
    #[test]
    fn solo_changes_only_the_views_and_restores_previous_visibility() {
        let mut app=App::new(None);
        app.doc.replace(putiacnc_core::load_project(include_str!("../../tests/data/two_ops_toolchange.project.json")).unwrap(), String::new());
        app.regenerate();
        let id=app.doc.data().ops[0].id;
        app.doc.set_hidden_ops(vec![id]);
        app.ui.step=crate::app::Step::Operations;app.ui.ops_split=true;
        let ctx=egui::Context::default();
        let frame=|app:&mut App|{let _=ctx.run(egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1600.0,1000.0))),..Default::default()},|ctx|app.ui_frame(ctx));};
        for _ in 0..4 {frame(&mut app);}
        let before=app.doc.data().clone();let program=app.tp.state.output.as_ref().unwrap().lines.clone();
        app.canvas.solo_op=Some(id);
        for _ in 0..4 {frame(&mut app);}
        assert_eq!(app.ui.v3.hid,vec![false,true]);
        assert_eq!(*app.doc.data(),before,"Solo is temporary view state, not project/operation membership");
        assert_eq!(app.tp.state.output.as_ref().unwrap().lines,program);
        app.canvas.solo_op=None;for _ in 0..4 {frame(&mut app);}
        assert_eq!(app.ui.v3.hid,vec![true,false]);
    }
}

#[cfg(test)]
mod scrub_tests {
    use super::*;
    /// Moving the play position back along the timeline keeps the simulation (no rebuild) and starts from a kept copy of the surface,
    /// not from the uncut stock.
    #[test]
    fn scrubbing_back_neither_rebuilds_nor_starts_from_the_uncut_stock() {
        let mut app = App::new(None);
        app.doc.replace(putiacnc_core::load_project(include_str!("../../tests/data/two_ops_toolchange.project.json")).unwrap(), String::new());
        app.regenerate();
        app.ui.step = crate::app::Step::Export;
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |app: &mut App| { t += 0.1; let _ = ctx.run(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1000.0))), time: Some(t), ..Default::default() }, |ctx| app.ui_frame(ctx)); };
        for _ in 0..40 { frame(&mut app); if app.ui.v3.sim.is_some() && !app.ui.v3.catching_up && app.ui.v3.ver == app.tp.state.out_ver { break; } }
        let n = app.ui.v3.rp.moves.len();
        assert!(n > 20 && app.ui.v3.sim.as_ref().unwrap().done == n, "built to the end");
        let gen = app.ui.v3.gen;
        for frac in [0.6, 0.3, 0.55, 0.35] {
            let before = app.ui.v3.sim.as_ref().unwrap().replayed;
            app.ui.v3.t = app.ui.v3.total * frac;
            for _ in 0..5 { frame(&mut app); }
            let idx = app.ui.v3.cum.partition_point(|&c| c <= app.ui.v3.t + 1e-12);
            let sim = app.ui.v3.sim.as_ref().unwrap();
            assert_eq!(app.ui.v3.gen, gen, "the simulation is not made again");
            assert_eq!(sim.done, idx, "at {frac}");
            // from the uncut stock it would cut all `idx` moves again; from the nearest kept copy only the few after it
            let work = (sim.replayed - before) as usize;
            assert!(work <= n / 4 && work < idx, "at {frac}: {work} moves cut again to reach step {idx} of {n}");
        }
    }

    #[test]
    fn toolpath_3d_mesh_cache_reuses_on_idle_and_invalidates_on_view_change() {
        let mut app = App::new(None);
        app.doc.replace(
            putiacnc_core::load_project(include_str!("../../tests/data/two_ops_toolchange.project.json")).unwrap(),
            String::new(),
        );
        app.regenerate();
        app.ui.step = crate::app::Step::Export;
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |app: &mut App| {
            t += 0.1;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 1000.0))),
                    time: Some(t),
                    ..Default::default()
                },
                |ctx| app.ui_frame(ctx),
            );
        };
        for _ in 0..40 {
            frame(&mut app);
            if app.ui.v3.sim.is_some() && !app.ui.v3.catching_up && app.ui.v3.ver == app.tp.state.out_ver {
                break;
            }
        }
        let cache_id = egui::Id::new(("v3_toolpath_mesh", app.ui.v3.part));
        frame(&mut app);
        let first = ctx
            .data(|d| d.get_temp::<Arc<Cached3dToolpathMesh>>(cache_id))
            .expect("3D toolpath mesh cached");
        assert!(!first.mesh.is_empty());

        // Idle frame with identical state must reuse the exact same cached Arc.
        frame(&mut app);
        let second = ctx
            .data(|d| d.get_temp::<Arc<Cached3dToolpathMesh>>(cache_id))
            .expect("cached after idle");
        assert!(Arc::ptr_eq(&first, &second), "idle frame must hit the 3D mesh cache");

        // Camera orbit must invalidate and rebuild the mesh.
        app.ui.v3.yaw += 0.25;
        frame(&mut app);
        let orbited = ctx
            .data(|d| d.get_temp::<Arc<Cached3dToolpathMesh>>(cache_id))
            .expect("cached after orbit");
        assert!(!Arc::ptr_eq(&first, &orbited), "camera orbit must invalidate the 3D mesh cache");

        // Toggling toolpath overlay off must produce an empty mesh (only rapids if enabled).
        app.canvas.overlays.toolpath = false;
        app.canvas.overlays.rapids = false;
        frame(&mut app);
        let hidden = ctx
            .data(|d| d.get_temp::<Arc<Cached3dToolpathMesh>>(cache_id))
            .expect("cached after hiding overlays");
        assert!(hidden.mesh.is_empty(), "hiding toolpath and rapids must clear the 3D mesh");
    }
}
