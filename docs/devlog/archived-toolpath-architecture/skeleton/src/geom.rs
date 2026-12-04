//! Geometry IR: what a strategy receives. Millimetres (f64), y up, origin at the stock's lower-left corner.
//!
//! Segments are lines or circular arcs (bulge polylines, the DXF `LWPOLYLINE` convention), so an importer can keep the arcs it
//! reads and the post can write them as G2/G3 without refitting. Clipper still does offsets and booleans: `kernel_paths` flattens
//! to the 1/1000 mm integer paths `putiacnc_core::clip` takes.
use putiacnc_core::clip;
use putiacnc_core::model::ProjectData;
use serde::{Deserialize, Serialize};

pub type P2 = [f64; 2];

/// Storage scale of `LoopData.pts`: 1/1000 mm.
pub const UM: f64 = 1000.0;

/// One vertex. The segment to the next vertex is straight (`bulge == 0`) or an arc with `bulge = tan(sweep / 4)`, positive =
/// counter-clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub p: P2,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub bulge: f64,
}

fn is_zero(v: &f64) -> bool { *v == 0.0 }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Contour {
    pub verts: Vec<Vertex>,
    pub closed: bool,
}

impl Contour {
    pub fn polyline(pts: &[P2], closed: bool) -> Self {
        Contour { verts: pts.iter().map(|&p| Vertex { p, bulge: 0.0 }).collect(), closed }
    }

    fn segments(&self) -> impl Iterator<Item = (Vertex, P2)> + '_ {
        let n = self.verts.len();
        let m = if self.closed { n } else { n.saturating_sub(1) };
        (0..m).map(move |i| (self.verts[i], self.verts[(i + 1) % n].p))
    }

    /// Signed area in mm², positive = counter-clockwise. Arc segments count their circular segment.
    pub fn signed_area(&self) -> f64 {
        if !self.closed { return 0.0; }
        self.segments()
            .map(|(a, b)| {
                let tri = (a.p[0] * b[1] - b[0] * a.p[1]) / 2.0;
                if a.bulge == 0.0 { return tri; }
                let th = 4.0 * a.bulge.atan();
                let c = ((b[0] - a.p[0]).powi(2) + (b[1] - a.p[1]).powi(2)).sqrt();
                let r = c / (2.0 * (th / 2.0).sin().abs());
                tri + 0.5 * r * r * (th.abs() - th.abs().sin()) * th.signum()
            })
            .sum()
    }

    /// Points within `tol` mm of the true outline (arcs become chords). The last point of a closed contour is not repeated.
    pub fn flatten(&self, tol: f64) -> Vec<P2> {
        let mut out = Vec::with_capacity(self.verts.len());
        for (a, b) in self.segments() {
            out.push(a.p);
            if a.bulge == 0.0 { continue; }
            let th = 4.0 * a.bulge.atan();
            let (dx, dy) = (b[0] - a.p[0], b[1] - a.p[1]);
            let c = (dx * dx + dy * dy).sqrt();
            if c < 1e-12 { continue; }
            let r = c / (2.0 * (th / 2.0).sin().abs());
            // centre: on the chord's normal, at distance r·cos(θ/2) from its midpoint, on the side the arc turns to
            let h = r * (th / 2.0).cos().abs() * if th.abs() > std::f64::consts::PI { -1.0 } else { 1.0 };
            let s = th.signum();
            let ctr = [(a.p[0] + b[0]) / 2.0 - s * h * dy / c, (a.p[1] + b[1]) / 2.0 + s * h * dx / c];
            let a0 = (a.p[1] - ctr[1]).atan2(a.p[0] - ctr[0]);
            let step = 2.0 * (1.0 - tol.min(r) / r).acos().max(1e-3);
            let n = (th.abs() / step).ceil().max(1.0) as usize;
            for k in 1..n {
                let t = a0 + th * k as f64 / n as f64;
                out.push([ctr[0] + r * t.cos(), ctr[1] + r * t.sin()]);
            }
        }
        if !self.closed { if let Some(v) = self.verts.last() { out.push(v.p); } }
        out
    }
}

/// Where a shape came from. Today the index in `ProjectData.loops`; a stable id once shapes carry one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShapeId(pub u64);

/// A shape an operation uses, with the per-shape settings a strategy may honour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeRef {
    pub id: ShapeId,
    pub contour: Contour,
    /// Where a profile starts, as a fraction of the way round (`LoopData.start`).
    pub start: Option<f64>,
}

/// What one operation cuts, resolved before the strategy runs: closed contours (identical ones once, an even-odd region), open
/// paths, drill points.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GeometrySet {
    pub closed: Vec<ShapeRef>,
    pub open: Vec<ShapeRef>,
    pub points: Vec<P2>,
}

impl GeometrySet {
    /// From the storage form: the loops of operation `op_id`, in 1/1000 mm.
    pub fn from_project(data: &ProjectData, op_id: i64) -> Self {
        let mut g = GeometrySet::default();
        let mut seen = std::collections::HashSet::new();
        for (i, l) in data.loops.iter().enumerate().filter(|(_, l)| l.uses_operation(op_id)) {
            let pts: Vec<P2> = l.path().iter().map(|p| [p[0] as f64 / UM, p[1] as f64 / UM]).collect();
            if putiacnc_core::shapes::is_point(l) {
                if let Some(b) = putiacnc_core::shapes::bbox(l) { g.points.push([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]); }
                continue;
            }
            let shape = ShapeRef { id: ShapeId(i as u64), contour: Contour::polyline(&pts, l.closed()), start: l.start };
            if !l.closed() { g.open.push(shape); } else if pts.len() > 2 && seen.insert(l.pts.clone()) { g.closed.push(shape); }
        }
        g
    }

    /// The closed contours as Clipper input (1/1000 mm integers), flattened to `tol` mm.
    pub fn kernel_paths(&self, tol: f64) -> Vec<clip::Path> {
        self.closed
            .iter()
            .map(|s| s.contour.flatten(tol).iter().map(|p| [(p[0] * UM).round() as i64, (p[1] * UM).round() as i64]).collect())
            .collect()
    }
}
