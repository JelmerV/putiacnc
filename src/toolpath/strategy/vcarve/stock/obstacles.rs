//! Obstacle, fixture clamp, tool holder (vs clamps AND stock), cutter/shank envelope,
//! and machine XY/Z travel-limit checks for V-carve transitions and roughing omission.

use super::{XY_CLEAR_MARGIN, Z_CLEAR_MARGIN};
use crate::checks::{self, Holder};
use crate::model::{Clamp, Tool};
use crate::toolpath::input::PlanEnv;
use crate::toolpath::strategy::vcarve::medial::Boundary;
use crate::toolpath::ToolGeo;

/// Minimum safe-Z clearance above stock top to consider an above-stock partial retract feed link.
const ABOVE_STOCK_PARTIAL_Z_CLEAR: f64 = 1.0;

/// Why the machine information needed to prove a transition is missing. Unknown information is
/// never confused with a known unsafe configuration ([`ConfigViolation`]): with unknown information
/// a full retract is still emitted, but as an `UnverifiedRetract`, never as a `ValidatedTransition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::toolpath::strategy::vcarve) enum UnknownMachineInfo {
    /// The project has no machine, or its X/Y/Z travel is missing, zero or not finite.
    Travel,
    /// The holder check is switched on, but the holder diameter or the tool's stick-out is missing.
    Holder,
}

/// A known configuration in which no transition can be legal, whatever its path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::toolpath::strategy::vcarve) enum ConfigViolation {
    /// Stock thickness plus the safe-Z clearance above the stock exceeds the machine's Z travel.
    SafeZBeyondTravel { needed: f64, travel: f64 },
    /// Safe Z is below the stock top (or not finite).
    SafeZBelowStock { sz: f64, z0: f64 },
}

/// What the checker knows about the machine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::toolpath::strategy::vcarve) enum MachineKnowledge {
    Known,
    Unknown(UnknownMachineInfo),
}

/// Why one full-retract move is illegal, with a known machine or known geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::toolpath::strategy::vcarve) enum RetractHazard {
    Config(ConfigViolation),
    InvalidClamp {
        clamp: usize,
    },
    OutsideZTravel {
        z: f64,
    },
    /// A point of the retract lies outside the machine's X/Y travel.
    OutsideTravel {
        x: f64,
        y: f64,
    },
    /// The cutter or shank touches a clamp along the retract (lift, traverse or approach).
    ClampCutter {
        clamp: usize,
    },
    /// The holder touches a clamp along the retract.
    ClampHolder {
        clamp: usize,
    },
    /// The tool sticks out less than the entry depth: the holder would reach the stock.
    InsufficientStickout {
        stick: f64,
        depth: f64,
    },
    /// A coordinate is not finite.
    NonFinite,
}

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
    /// parameters are all finite and valid and no [`ConfigViolation`] holds. When false, all
    /// non-full-retract transitions refuse.
    pub(in crate::toolpath::strategy::vcarve) obstacles_known: bool,
    travel_known: bool,
    knowledge: MachineKnowledge,
    violation: Option<ConfigViolation>,
    invalid_clamp: Option<usize>,
}

impl<'a> ObstacleChecker<'a> {
    pub(in crate::toolpath::strategy::vcarve) fn new(
        env: &'a PlanEnv,
        tool: &Tool,
        z0: f64,
        sz: f64,
    ) -> Self {
        let holder = if env.holder_on {
            match env.holder {
                Some(dia)
                    if dia.is_finite()
                        && dia > 0.0
                        && tool.stick.is_finite()
                        && tool.stick > 0.0 =>
                {
                    Some(Holder {
                        r: dia * 0.5 + XY_CLEAR_MARGIN,
                        stick: tool.stick,
                    })
                }
                _ => None,
            }
        } else {
            None
        };
        let holder_ok = !env.holder_on || holder.is_some();
        let stock_t = env.stock[2];
        // Check the raw machine copy (before `machines::normalize` fills defaults!) so a missing
        // machine or missing or zero machine dimensions conservatively refuse novel low/partial links.
        let raw_dims_ok = env
            .raw
            .is_some_and(|raw| raw.travel.iter().all(|v| v.is_finite() && *v > 0.0));
        let [machine_x, machine_y, machine_z] = env.travel;
        let travel_ok = raw_dims_ok
            && machine_x.is_finite()
            && machine_y.is_finite()
            && machine_z.is_finite()
            && machine_x > 0.0
            && machine_y > 0.0
            && machine_z > 0.0;
        let violation = if !(sz.is_finite() && z0.is_finite()) || sz < z0 {
            Some(ConfigViolation::SafeZBelowStock { sz, z0 })
        } else if travel_ok && stock_t.is_finite() && stock_t + (sz - z0) > machine_z + 1e-6 {
            Some(ConfigViolation::SafeZBeyondTravel {
                needed: stock_t + (sz - z0),
                travel: machine_z,
            })
        } else {
            None
        };
        let dims_ok = travel_ok && stock_t.is_finite() && stock_t > 0.0 && violation.is_none();
        let invalid_clamp = env.clamps.iter().position(|c| {
            !(c.x.is_finite()
                && c.y.is_finite()
                && c.w.is_finite()
                && c.h.is_finite()
                && c.height.is_finite()
                && (c.x + c.w).is_finite()
                && (c.y + c.h).is_finite()
                && c.w > 0.0
                && c.h > 0.0
                && c.height >= 0.0)
        });
        let shank_r = (tool.shank * 0.5).max(tool.dia * 0.5).max(0.0);
        let body_r = shank_r + XY_CLEAR_MARGIN;
        let flute = if tool.flute.is_finite() && tool.flute > 0.0 {
            tool.flute
        } else {
            0.0
        };
        Self {
            clamps: &env.clamps,
            holder,
            body_r,
            flute,
            shank_r,
            machine_x,
            machine_y,
            machine_z,
            stock_t,
            z0,
            sz,
            obstacles_known: holder_ok && dims_ok && invalid_clamp.is_none(),
            travel_known: travel_ok,
            knowledge: if !travel_ok || !(stock_t.is_finite() && stock_t > 0.0) {
                MachineKnowledge::Unknown(UnknownMachineInfo::Travel)
            } else if !holder_ok {
                MachineKnowledge::Unknown(UnknownMachineInfo::Holder)
            } else {
                MachineKnowledge::Known
            },
            violation,
            invalid_clamp,
        }
    }

    pub(in crate::toolpath::strategy::vcarve) fn invalid_clamp(&self) -> Option<usize> {
        self.invalid_clamp
    }

    /// Check a planned segment in stock coordinates, allowing for the post's coordinate rounding.
    pub(in crate::toolpath::strategy::vcarve) fn clamp_contact(
        &self,
        mut a: [f64; 3],
        mut b: [f64; 3],
    ) -> Option<(usize, checks::Part)> {
        a[2] -= Z_CLEAR_MARGIN;
        b[2] -= Z_CLEAR_MARGIN;
        self.clamps.iter().enumerate().find_map(|(i, c)| {
            checks::clamp_contact_seg(c, a, b, self.body_r, self.holder).map(|part| (i, part))
        })
    }

    /// What is known about the machine (travel, holder and clamp data).
    pub(in crate::toolpath::strategy::vcarve) fn knowledge(&self) -> MachineKnowledge {
        self.knowledge
    }

    /// Check an emitted segment or full-retract move `a -> b` (vertical lift, horizontal traverse at safe Z, or the
    /// rapid approach down to just above the stock), plus the depth the tool then plunges to.
    ///
    /// Always checked, because the data is known whatever the machine: finiteness, every
    /// well-formed clamp against cutter/shank body (and the holder when it is known), and the
    /// holder's stick-out against `entry_depth`, the depth below the real stock top (Z = 0, not the
    /// air-cut lifted `z0`) the tool then plunges to (when the holder is known). Checked only with
    /// known machine travel: machine X/Y travel and the safe-Z-vs-Z-travel configuration.
    pub(in crate::toolpath::strategy::vcarve) fn movement_hazard(
        &self,
        a: [f64; 3],
        b: [f64; 3],
        entry_depth: f64,
    ) -> Option<RetractHazard> {
        if let Some(clamp) = self.invalid_clamp {
            return Some(RetractHazard::InvalidClamp { clamp });
        }
        if let Some(v) = self.violation {
            return Some(RetractHazard::Config(v));
        }
        for p in [a, b] {
            if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
                return Some(RetractHazard::NonFinite);
            }
            if self.travel_known
                && (p[0] < -0.01
                    || p[1] < -0.01
                    || p[0] > self.machine_x + 0.01
                    || p[1] > self.machine_y + 0.01)
            {
                return Some(RetractHazard::OutsideTravel { x: p[0], y: p[1] });
            }
            if self.travel_known
                && self.stock_t.is_finite()
                && self.stock_t > 0.0
                && (p[2] < self.z0 - self.stock_t - 0.5
                    || p[2] > self.machine_z - self.stock_t + 0.02
                    || self.z0 - p[2] > self.machine_z + 1e-6)
            {
                return Some(RetractHazard::OutsideZTravel { z: p[2] });
            }
        }
        if let Some(h) = self.holder {
            if entry_depth.is_finite() && entry_depth + Z_CLEAR_MARGIN >= h.stick {
                return Some(RetractHazard::InsufficientStickout {
                    stick: h.stick,
                    depth: entry_depth,
                });
            }
        }
        // Same frame as `checks::run` and `seg_clear_of_clamps`: clamp heights against move Z.
        self.clamp_contact(a, b).map(|(clamp, part)| match part {
            checks::Part::Cutter => RetractHazard::ClampCutter { clamp },
            checks::Part::Holder => RetractHazard::ClampHolder { clamp },
        })
    }

    /// True if the straight 3D move `a -> b` stays clear of configured clamps (cutter + holder).
    pub(super) fn seg_clear_of_clamps(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        if self.clamps.is_empty() {
            return true;
        }
        if !self.obstacles_known {
            return false;
        }
        self.clamp_contact(a, b).is_none()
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
    pub(in crate::toolpath::strategy::vcarve) fn seg_clear_of_obstacles(
        &self,
        a: [f64; 3],
        b: [f64; 3],
    ) -> bool {
        if !self.obstacles_known {
            return false;
        }
        for p in [a, b] {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return false;
            }
            if p[0] < -0.01
                || p[1] < -0.01
                || p[0] > self.machine_x + 0.01
                || p[1] > self.machine_y + 0.01
            {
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
