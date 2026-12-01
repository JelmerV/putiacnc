//! 2D canvas state owned by `App.canvas`: camera, active mode/drag/node/tab editing, drawing tool options,
//! snap/grid toggles, view overlays, and 2D preview textures.
use crate::app::{Drag, Mode, NodeDrag};
use eframe::egui::Vec2;
use std::collections::BTreeSet;

pub struct CanvasState {
    // View & layout
    pub scale: f32,
    pub offset: Vec2,
    pub fit_pending: bool,
    /// Fit the 3D view (menu or F key while the 3D preview is open).
    pub fit3d_pending: bool,
    /// Where the 3D side of the split view was drawn last frame (None when the split is not showing).
    pub split_rect: Option<eframe::egui::Rect>,
    pub view_touched: bool,
    pub canvas_left: f32,
    /// Right edge of the drawing area on screen, so panels that hang off the palette can stay inside it.
    pub canvas_right: f32,
    /// How much taller the tool palette is than one row (it wraps in a narrow canvas); the bars below move down by it.
    pub palette_extra: f32,
    /// The palette height the last Fit made room for, and whether the view was moved or zoomed by hand since.
    pub fit_extra: f32,
    /// Bottom edge of the palette and the option bar under it, on screen: tool dialogs open just below.
    pub bars_bottom: f32,
    /// What the zoom card asked for this frame, applied by the drawing or the 3D view.
    pub zoom_act: Option<crate::zoomcard::Act>,

    // Interaction & mode
    pub mode: Mode,
    pub drag: Drag,
    /// The selection shows rotate handles instead of resize handles (click a selected shape again).
    pub rotate_mode: bool,
    /// Centre of rotation while in rotate mode (the selection's centre when entering it).
    pub rot_pivot: Option<[f64; 2]>,
    /// The selection the rotate mode belongs to: it ends when the selection changes.
    pub rot_sel: BTreeSet<usize>,
    pub poly: Vec<[f64; 2]>,
    /// The Measure tool: the first point, then the second (a finished measurement stays until the next click or Esc). Never saved.
    pub measure: Vec<[f64; 2]>,
    /// Operation whose holding tabs are being placed on the canvas, and the tab being dragged.
    pub tab_edit: Option<i64>,
    pub tab_drag: Option<usize>,
    /// Shape whose points are being edited, the selected points, the running drag and the simplify settings.
    pub node_edit: Option<usize>,
    pub node_sel: BTreeSet<usize>,
    pub node_drag: NodeDrag,
    pub node_tol: f64,
    pub pick_cycle: Option<([f64; 2], Vec<usize>, usize)>,
    pub solo_op: Option<i64>,
    /// The preview of the tool whose dialog is open, and whether previews are wanted.
    pub ghost: crate::preview::Ghost,
    pub preview_on: bool,
    /// Where the right-click menu on the selection is open (screen position).
    pub ctx_menu: Option<eframe::egui::Pos2>,
    /// Typed values for the shape being drawn (see `dynin.rs`).
    pub dyn_in: Option<crate::dynin::DynIn>,
    /// While dragging a selection: the snap point it jumped to, for the marker.
    pub snap_hit: std::cell::Cell<Option<crate::osnap::Hit>>,
    /// Setting the backdrop scale from two clicked points: the real distance typed so far (mm). Active while Some.
    pub bd_scale: Option<f64>,
    pub selection_aspect_lock: bool,
    pub selection_anchor: usize,

    // Drawing options & display toggles
    /// Ellipse tool: draw circles from the centre (size by radius or diameter) instead of ellipses by their box.
    pub circle_mode: bool,
    pub circle_diam: bool,
    pub rect_radius: f64,
    /// Polygon tool: number of sides (points for a star), star or plain polygon, and the star's inner radius in percent.
    pub poly_sides: f64,
    pub poly_star: bool,
    pub poly_inner: f64,
    /// Point tool: place a ring of holes (bolt circle) instead of single points, and how many.
    pub point_ring: bool,
    /// Point tool: a rectangular grid of points (columns x rows) dragged out as a box.
    pub point_grid: bool,
    pub grid_cols: f64,
    pub grid_rows: f64,
    pub point_count: f64,
    pub point_sweep: f64,
    pub grid_on: bool,
    pub snap_on: bool,
    pub snap_mm: f64,
    /// Object snap: corners, midpoints, centres and crossings of the drawing (and the stock).
    pub osnap_on: bool,
    /// How close the pointer must be to a snap point, in mm (set from the zoom every frame).
    pub snap_tol_mm: f64,
    /// Shapes the pointer must not snap to (the ones being moved or edited).
    pub snap_skip: Vec<usize>,
    /// Trim tool: false trims, true extends.
    pub trim_extend: bool,
    pub show_toolpath: bool,
    pub show_rapids: bool,
    pub show_machine_area: bool,
    pub show_rulers: bool,
    pub show_axes: bool,
    pub show_badges: bool,
    pub show_clamps: bool,
    /// Mark the loose ends of open contours on the drawing.
    pub show_open_ends: bool,
    /// Picture of the 3D model for the 2D view, and which model it is for.
    pub relief_tex: Option<(String, eframe::egui::TextureHandle)>,
    /// The backdrop as a texture (keyed by the picture it was made from).
    pub backdrop_tex: Option<(usize, eframe::egui::TextureHandle)>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            scale: 2.0,
            offset: Vec2::ZERO,
            fit_pending: true,
            fit3d_pending: false,
            split_rect: None,
            view_touched: false,
            canvas_left: 0.0,
            canvas_right: 0.0,
            palette_extra: 0.0,
            fit_extra: 0.0,
            bars_bottom: 0.0,
            zoom_act: None,

            mode: Mode::Select,
            drag: Drag::None,
            rotate_mode: false,
            rot_pivot: None,
            rot_sel: BTreeSet::new(),
            poly: Vec::new(),
            measure: Vec::new(),
            tab_edit: None,
            tab_drag: None,
            node_edit: None,
            node_sel: BTreeSet::new(),
            node_drag: NodeDrag::None,
            node_tol: 0.05,
            pick_cycle: None,
            solo_op: None,
            ghost: Default::default(),
            preview_on: true,
            ctx_menu: None,
            dyn_in: None,
            snap_hit: std::cell::Cell::new(None),
            bd_scale: None,
            selection_aspect_lock: false,
            selection_anchor: 6,

            circle_mode: false,
            circle_diam: false,
            rect_radius: 0.0,
            poly_sides: 6.0,
            poly_star: false,
            poly_inner: 50.0,
            point_ring: false,
            point_grid: false,
            grid_cols: 4.0,
            grid_rows: 3.0,
            point_count: 6.0,
            point_sweep: 360.0,
            grid_on: true,
            snap_on: true,
            snap_mm: 1.0,
            osnap_on: true,
            snap_tol_mm: 0.5,
            snap_skip: Vec::new(),
            trim_extend: false,
            show_toolpath: true,
            show_rapids: false,
            show_machine_area: true,
            show_rulers: true,
            show_axes: false,
            show_badges: true,
            show_clamps: true,
            show_open_ends: false,
            relief_tex: None,
            backdrop_tex: None,
        }
    }
}
