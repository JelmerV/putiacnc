//! Obstacle, fixture clamp, tool holder (vs clamps AND stock), cutter/shank envelope,
//! and machine XY/Z travel-limit checks for V-carve transitions and roughing omission.

use super::{XY_CLEAR_MARGIN, Z_CLEAR_MARGIN};
use crate::checks::{self, Holder};
use crate::model::{Clamp, Machine, ProjectData, Tool};
use crate::toolpath::strategy::vcarve::medial::Boundary;
use crate::toolpath::ToolGeo;

/// Minimum safe-Z clearance above stock top to consider an above-stock partial retract feed link.
const ABOVE_STOCK_PARTIAL_Z_CLEAR: f64 = 1.0;

/// Checks fixture clamps, tool holder (against both clamps and stock surface), cutter/shank
/// body envelope, and machine XY/Z travel bounds.
pub(in crate::toolpath::strategy::vcarve) struct ObstacleChecker<'a> {
    clamps: &'a [Clamp],
    holder: Option<Holder>,
    body_r: f64,
    flute: f64,
    shank_r: f64,
    machine_x: f64,
    machine_y: f64,
    machine_z: f64,
    stock_t: f64,
    z0: f64,
    sz: f64,
    /// True only when machine XY/Z travel, stock thickness, clamp geometry, and enabled holder
    /// parameters are all finite and valid. When false, all non-full-retract transitions refuse.
    pub(in crate::toolpath::strategy::vcarve) obstacles_known: bool,
}

impl<'a> ObstacleChecker<'a> {
    pub(in crate::toolpath::strategy::vcarve) fn new(
        data: &'a ProjectData,
        machine: &'a Machine,
        tool: &Tool,
        z0: f64,
        sz: f64,
    ) -> Self {
        let holder = if machine.holder_on {
            match machine.holder {
                Some(dia) if dia.is_finite() && dia > 0.0 && tool.stick.is_finite() && tool.stick > 0.0 => {
                    Some(Holder { r: dia * 0.5 + XY_CLEAR_MARGIN, stick: tool.stick })
                }
                _ => None,
            }
        } else {
            None
        };
        let holder_ok = !machine.holder_on || holder.is_some();
        let stock_t = data.stock.t;
        // Check raw user-supplied `data.machine` (before `machines::normalize` fills defaults!)
        // so missing or zero machine dimensions conservatively refuse novel low/partial links.
        let raw_dims_ok = data.machine.as_ref().is_some_and(|raw| {
            raw.x.is_finite()
                && raw.y.is_finite()
                && raw.z.is_finite()
                && raw.x > 0.0
                && raw.y > 0.0
                && raw.z > 0.0
        });
        let dims_ok = raw_dims_ok
            && machine.x.is_finite()
            && machine.y.is_finite()
            && machine.z.is_finite()
            && machine.x > 0.0
            && machine.y > 0.0
            && machine.z > 0.0
            && stock_t.is_finite()
            && stock_t > 0.0
            && z0.is_finite()
            && sz.is_finite()
            && sz >= z0
            && (stock_t + (sz - z0)) <= machine.z + 1e-6;
        let clamps_ok = data.clamps.iter().all(|c| {
            c.x.is_finite()
                && c.y.is_finite()
                && c.w.is_finite()
                && c.h.is_finite()
                && c.height.is_finite()
                && c.w >= 0.0
                && c.h >= 0.0
                && c.height >= 0.0
        });
        let shank_r = (tool.shank * 0.5).max(tool.dia * 0.5).max(0.0);
        let body_r = shank_r + XY_CLEAR_MARGIN;
        let flute = if tool.flute.is_finite() && tool.flute > 0.0 {
            tool.flute
        } else {
            0.0
        };
        Self {
            clamps: &data.clamps,
            holder,
            body_r,
            flute,
            shank_r,
            machine_x: machine.x,
            machine_y: machine.y,
            machine_z: machine.z,
            stock_t,
            z0,
            sz,
            obstacles_known: holder_ok && dims_ok && clamps_ok,
        }
    }

    /// True if the straight 3D move `a -> b` stays clear of configured clamps (cutter + holder).
    pub(super) fn seg_clear_of_clamps(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        if self.clamps.is_empty() {
            return true;
        }
        if !self.obstacles_known {
            return false;
        }
        self.clamps
            .iter()
            .all(|c| checks::clamp_contact_seg(c, a, b, self.body_r, self.holder).is_none())
    }

    /// True if the enabled tool holder stays strictly above the stock surface `z0` along `a -> b`.
    #[inline]
    pub(super) fn seg_holder_clears_stock(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        let Some(h) = self.holder else {
            return true;
        };
        let low_z = a[2].min(b[2]);
        low_z + h.stick > self.z0 + Z_CLEAR_MARGIN
    }

    /// True if the straight 3D move `a -> b` satisfies machine XY and Z travel limits,
    /// spoilboard bounds, clamp clearance (cutter + holder), and holder-vs-stock clearance.
    pub(in crate::toolpath::strategy::vcarve) fn seg_clear_of_obstacles(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        if !self.obstacles_known {
            return false;
        }
        for p in [a, b] {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return false;
            }
            if p[0] < -0.01 || p[1] < -0.01 || p[0] > self.machine_x + 0.01 || p[1] > self.machine_y + 0.01 {
                return false;
            }
            // Enforce machine Z travel envelope and stock bottom bound (matches checks::run).
            if p[2] < self.z0 - self.stock_t - 0.5 {
                return false;
            }
            if p[2] > self.sz + 1e-6 || (self.sz - p[2]) > self.machine_z + 1e-6 {
                return false;
            }
            if (self.z0 - p[2]) > self.machine_z + 1e-6 {
                return false;
            }
        }
        self.seg_holder_clears_stock(a, b) && self.seg_clear_of_clamps(a, b)
    }

    /// Conservative horizontal radius of the cutter (including shank above `flute` or `z_full`)
    /// at height slice `slice_h >= 0` (depth below `z0`) when the tip is at `tip_depth >= slice_h`.
    #[inline]
    pub(super) fn cutter_radius_at(&self, geo: &ToolGeo, tip_depth: f64, slice_h: f64) -> f64 {
        let dz = (tip_depth - slice_h).max(0.0);
        let mut r = geo.r_at(dz);
        if (self.flute > 0.0 && dz > self.flute) || dz > geo.z_full + 1e-9 {
            r = r.max(self.shank_r);
        }
        r
    }

    /// True if the tool's non-cutting shank does not rub solid walls along `(a_xy, da) -> (b_xy, db)`,
    /// and the move stays strictly inside `boundary` with full cutter/shank clearance.
    pub(in crate::toolpath::strategy::vcarve) fn boundary_permits_with_shank(
        &self,
        boundary: &Boundary,
        geo: &ToolGeo,
        a_xy: [f64; 2],
        da: f64,
        b_xy: [f64; 2],
        db: f64,
    ) -> bool {
        if self.flute > 0.0 && da.max(db) > self.flute + 1e-6 {
            // Below flute cutting length: require full shank clearance along the entire segment.
            let r_shank = self.shank_r + XY_CLEAR_MARGIN;
            let mid = [0.5 * (a_xy[0] + b_xy[0]), 0.5 * (a_xy[1] + b_xy[1])];
            return boundary.contains(a_xy)
                && boundary.contains(b_xy)
                && boundary.contains(mid)
                && boundary.permits_flat(a_xy, b_xy, r_shank);
        }
        let ra = self.cutter_radius_at(geo, da, 0.0) + XY_CLEAR_MARGIN;
        let rb = self.cutter_radius_at(geo, db, 0.0) + XY_CLEAR_MARGIN;
        let mid = [0.5 * (a_xy[0] + b_xy[0]), 0.5 * (a_xy[1] + b_xy[1])];
        boundary.contains(a_xy)
            && boundary.contains(b_xy)
            && boundary.contains(mid)
            && boundary.permits_cone(a_xy, b_xy, ra, rb)
    }

    /// Candidate above-stock partial-retract Z height (`> z0` and `< sz`), or `None` when
    /// safe Z is already close to stock top or obstacles/machine parameters are unknown.
    pub(super) fn above_stock_partial_z(&self) -> Option<f64> {
        if !self.obstacles_known {
            return None;
        }
        let z_part = self.z0 + ABOVE_STOCK_PARTIAL_Z_CLEAR;
        if self.sz >= z_part + 1.0 && (self.sz - z_part) <= self.machine_z + 1e-6 {
            Some(z_part)
        } else {
            None
        }
    }
}
