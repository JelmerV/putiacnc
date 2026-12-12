//! Operation-local swept-stock evidence, spatial sweep indexing, inner-approximation clearance
//! proofs, obstacle/holder/shank/machine-Z checks, roughing omission, traversed-graph candidate
//! search, and unified validated transition planning (Phase 4 + final stabilization).

mod evidence;
mod grid;
pub(super) mod obstacles;
mod proof;
mod rough_omit;
mod transition;
mod traversed;

pub(super) use evidence::StockEvidence;
pub(super) use obstacles::ObstacleChecker;
pub(super) use obstacles::{MachineKnowledge, UnknownMachineInfo};
pub(super) use transition::{select_transition, TransitionFailure};

/// Conservative XY margin (mm) covering 0.006 mm radial margin, 0.015 mm chord error,
/// imperial post rounding (0.00254 mm), and floating-point slack.
pub(super) const XY_CLEAR_MARGIN: f64 = 0.025;
/// Conservative Z margin (mm) covering vertical rounding and numerical slack.
pub(super) const Z_CLEAR_MARGIN: f64 = 0.015;

#[inline]
pub(super) fn dist2_xy(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}

#[cfg(test)]
mod tests {
    use super::obstacles::RetractHazard;
    use super::transition::{Transition, APPROACH_CLEARANCE};
    use super::*;
    use crate::clip::Path;
    use crate::model::{Clamp, Machine, ProjectData, Tool};
    use crate::shapes;
    use crate::toolpath::geom::S;
    use crate::toolpath::oppath::{Item, MoveKind, Seg};
    use crate::toolpath::strategy::vcarve::medial::Boundary;
    use crate::toolpath::strategy::vcarve::route::MotionCost;
    use crate::toolpath::ToolGeo;

    fn test_tool() -> Tool {
        Tool {
            id: "v90".into(),
            name: "90 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 16.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 2.0,
            notes: String::new(),
            tip: 0.0,
            arc: 0.0,
            concave: false,
            flute: 10.0,
            shank: 6.0,
            stick: 25.0,
            color: None,
            number: None,
            length_offset: None,
        }
    }

    fn test_project_and_machine() -> (ProjectData, Machine) {
        let mut d = shapes::blank_project().data;
        d.stock.w = 120.0;
        d.stock.h = 120.0;
        d.stock.t = 15.0;
        let m = Machine {
            x: 300.0,
            y: 300.0,
            z: 80.0,
            rapid: 3000.0,
            tsc: 1.0,
            accel: Some(300.0),
            accel_y: Some(300.0),
            accel_z: Some(100.0),
            rate: Some(3000.0),
            rate_y: Some(3000.0),
            rate_z: Some(800.0),
            junction: Some(0.01),
            ..Machine::default()
        };
        d.machine = Some(m.clone());
        (d, m)
    }

    #[test]
    fn union_of_flat_sweeps_proves_wide_cone_clear_and_rejects_uncut_gap() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs = ObstacleChecker::new(&obs_env, &tool, 0.0, 5.0);
        let mut stock = StockEvidence::new();

        let mut items = Vec::new();
        for &y in &[10.0, 11.4, 12.8, 14.2] {
            items.push(Item::Move(Seg::new(
                true,
                [Some(5.0), Some(y), Some(5.0)],
                0.0,
                MoveKind::Approach,
                1,
                false,
            )));
            items.push(Item::Move(Seg::new(
                false,
                [None, None, Some(-3.0)],
                400.0,
                MoveKind::Plunge,
                1,
                false,
            )));
            items.push(Item::Move(Seg::new(
                false,
                [Some(40.0), Some(y), None],
                1200.0,
                MoveKind::Cut,
                1,
                false,
            )));
            items.push(Item::Move(Seg::new(
                true,
                [None, None, Some(5.0)],
                0.0,
                MoveKind::Retract,
                1,
                false,
            )));
        }
        stock.record_committed_flat_moves(&items, [0.0, 0.0, 5.0], 0.0, 1.5);

        let mut scratch = Vec::new();
        assert!(stock.is_cone_segment_cleared(
            [10.0, 12.1],
            2.5,
            [30.0, 12.1],
            2.5,
            &geo,
            &obs,
            &mut scratch
        ));
        assert!(!stock.is_cone_segment_cleared(
            [10.0, 12.1],
            3.05,
            [30.0, 12.1],
            3.05,
            &geo,
            &obs,
            &mut scratch
        ));
        assert!(!stock.is_cone_segment_cleared(
            [10.0, 14.5],
            2.0,
            [30.0, 14.5],
            2.0,
            &geo,
            &obs,
            &mut scratch
        ));
    }

    #[test]
    fn obstacle_checker_rejects_clamp_holder_stock_collision_and_machine_z_limits() {
        let (mut d, mut m) = test_project_and_machine();
        let tool = test_tool();
        d.clamps.push(Clamp {
            x: 20.0,
            y: 5.0,
            w: 10.0,
            h: 20.0,
            height: 8.0,
        });
        let obs_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs = ObstacleChecker::new(&obs_env, &tool, 0.0, 15.0);
        assert!(obs.obstacles_known);
        assert!(
            !obs.seg_clear_of_obstacles([10.0, 15.0, 1.0], [40.0, 15.0, 1.0]),
            "cutter hits clamp"
        );
        assert!(
            obs.seg_clear_of_obstacles([10.0, 15.0, 10.0], [40.0, 15.0, 10.0]),
            "clears clamp above height"
        );

        // Holder hits stock top when tip depth exceeds stick-out (even with NO clamps!).
        let (d_noclamp, mut m_h) = test_project_and_machine();
        m_h.holder_on = true;
        m_h.holder = Some(40.0);
        let mut stubby = tool.clone();
        stubby.stick = 3.0;
        let obs_stock_hit_env = crate::toolpath::input::PlanEnv::of(&d_noclamp, &m_h);
        let obs_stock_hit = ObstacleChecker::new(&obs_stock_hit_env, &stubby, 0.0, 15.0);
        assert!(obs_stock_hit.obstacles_known);
        assert!(
            !obs_stock_hit.seg_clear_of_obstacles([20.0, 20.0, -3.5], [30.0, 20.0, -3.5]),
            "holder underside (-0.5 mm) collides with stock top (0.0 mm) and must be rejected"
        );
        assert!(obs_stock_hit.seg_clear_of_obstacles([20.0, 20.0, -2.0], [30.0, 20.0, -2.0]));

        // Machine Z travel insufficient for stock.t (15) + safe_z (15) > machine.z (20) -> known unsafe, refused.
        let mut m_low_z = m.clone();
        m_low_z.z = 20.0;
        let obs_z_env = crate::toolpath::input::PlanEnv::of(&d_noclamp, &m_low_z);
        let obs_z = ObstacleChecker::new(&obs_z_env, &tool, 0.0, 15.0);
        assert!(
            !obs_z.obstacles_known,
            "insufficient machine Z travel must refuse every low link"
        );
        assert_eq!(
            obs_z.knowledge(),
            MachineKnowledge::Known,
            "known travel is not unknown information"
        );
        assert!(!obs_z.seg_clear_of_obstacles([20.0, 20.0, -1.0], [30.0, 20.0, -1.0]));

        // Missing holder diameter when holder_on == true must refuse.
        m.holder_on = true;
        m.holder = None;
        let obs_unknown_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs_unknown = ObstacleChecker::new(&obs_unknown_env, &tool, 0.0, 25.0);
        assert!(!obs_unknown.obstacles_known);
        assert!(!obs_unknown.seg_clear_of_obstacles([0.0, 80.0, 1.0], [10.0, 80.0, 1.0]));
    }

    #[test]
    fn checkpoint_rollback_leaves_no_future_sweep_leakage() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs = ObstacleChecker::new(&obs_env, &tool, 0.0, 5.0);
        let mut stock = StockEvidence::new();
        let mut scratch = Vec::new();

        let cp = stock.checkpoint();
        stock.record_v_move([10.0, 10.0, -4.0], [30.0, 10.0, -4.0], 0.0, &geo);
        assert!(stock.is_cone_segment_cleared(
            [12.0, 10.0],
            2.0,
            [28.0, 10.0],
            2.0,
            &geo,
            &obs,
            &mut scratch
        ));
        stock.rollback(cp);
        assert!(!stock.has_sweeps());
        assert!(!stock.is_cone_segment_cleared(
            [12.0, 10.0],
            2.0,
            [28.0, 10.0],
            2.0,
            &geo,
            &obs,
            &mut scratch
        ));
    }

    /// Adversarial regression: variable-depth traversed groove (deep -> shallow -> deep) MUST
    /// emit explicit vertical lifts BEFORE traversing shallower edges (zero unsafe diagonal XYZ)
    /// and every single emitted segment must be independently proven cleared by `StockEvidence`.
    #[test]
    fn adversarial_backtrack_variable_depth_lifts_vertically_and_proves_every_segment() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();
        let geo = ToolGeo::new(&tool);
        let obs_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs = ObstacleChecker::new(&obs_env, &tool, 0.0, 15.0);
        let cost = MotionCost::new(
            &crate::toolpath::input::MotionEnv::of(&m),
            &tool,
            0.0,
            15.0,
            2.0,
        );
        let s = S as i64;
        let outer: Path = vec![[0, 0], [50 * s, 0], [50 * s, 50 * s], [0, 50 * s]];
        let island: Path = vec![
            [14 * s, 14 * s],
            [14 * s, 26 * s],
            [36 * s, 26 * s],
            [36 * s, 14 * s],
        ];
        let boundary = Boundary::new(&[outer, island]);

        let mut stock = StockEvidence::new();
        // Record a groove around the island that starts DEEP (-4.0) at (8, 20) -> (8, 34),
        // then becomes SHALLOW (-1.0) across (8, 34) -> (42, 34), then DEEP (-4.0) down to (42, 20).
        let pts = [
            [8.0, 20.0, -4.0],
            [8.0, 34.0, -4.0],
            [42.0, 34.0, -1.0],
            [42.0, 20.0, -4.0],
        ];
        for w in pts.windows(2) {
            stock.record_v_move(w[0], w[1], 0.0, &geo);
        }
        let mut scratch = Vec::new();
        // Start slightly offset from node 0 (0.3 mm away, deeper at -3.5) to exercise entry connector too!
        let cur = [8.0, 20.0, -3.8];
        let entry = [42.0, 20.0, -3.8];
        let trans = select_transition(
            cur,
            entry,
            true,
            0.45 * 0.45,
            0.0,
            15.0,
            2.0,
            &boundary,
            &geo,
            &tool,
            &cost,
            &obs,
            &stock,
            true,
            &mut scratch,
        )
        .unwrap();
        assert!(matches!(trans, Transition::Validated(_)));
        let trans = trans.path();
        // Every single emitted segment below stock must be strictly cleared (no diagonal cut through shallow bridge!).
        assert!(!trans.segs.is_empty());
        assert_eq!(trans.segs[0].from, cur);
        for w in trans.segs.windows(2) {
            assert_eq!(w[0].to, w[1].from, "transition segments must be contiguous");
        }
        assert!((trans.end[0] - entry[0]).abs() < 1e-9 && (trans.end[1] - entry[1]).abs() < 1e-9);
        for seg in &trans.segs {
            if seg.from[2] < -1e-6 || seg.to[2] < -1e-6 {
                assert!(!seg.rapid, "no low-Z rapids");
                let has_xy = dist2_xy([seg.from[0], seg.from[1]], [seg.to[0], seg.to[1]]) > 1e-12;
                let has_z = (seg.to[2] - seg.from[2]).abs() > 1e-9;
                assert!(
                    !(has_xy && has_z),
                    "must lift vertically before traversing, got diagonal {seg:?}"
                );
                if has_xy {
                    assert!(
                        stock.is_cone_segment_cleared(
                            [seg.from[0], seg.from[1]],
                            (-seg.from[2]).max(0.0),
                            [seg.to[0], seg.to[1]],
                            (-seg.to[2]).max(0.0),
                            &geo,
                            &obs,
                            &mut scratch,
                        ),
                        "every below-stock backtrack segment must be proven cleared: {seg:?}"
                    );
                }
            }
        }
    }

    /// Adversarial regression: quantized endpoint mismatch (two points 0.015 mm apart sharing a
    /// TraversedGraph vkey) or legacy short link with unknown machine/holder/shank must be refused.
    #[test]
    fn adversarial_legacy_link_and_unknown_machine_rejected_conservatively() {
        let (d, mut m) = test_project_and_machine();
        let mut tool = test_tool();
        tool.flute = 1.0; // short flute, 6 mm shank!
        tool.shank = 6.0;
        let geo = ToolGeo::new(&tool);
        let cost = MotionCost::new(
            &crate::toolpath::input::MotionEnv::of(&m),
            &tool,
            0.0,
            15.0,
            2.0,
        );
        let s = S as i64;
        // Narrow 4 mm corridor: tip fits at depth 2 mm (r = 2 mm), but 6 mm shank (r = 3 mm) DOES NOT!
        let narrow: Path = vec![[0, 0], [20 * s, 0], [20 * s, 4 * s], [0, 4 * s]];
        let boundary = Boundary::new(&[narrow]);
        let stock = StockEvidence::new();
        let mut scratch = Vec::new();

        // Legacy short link (0.3 mm <= 0.45 mm) at depth 2.0 > flute 1.0 must be refused because shank rubs walls:
        // any XY move must happen strictly ABOVE stock (z > 0.0)!
        let obs_env = crate::toolpath::input::PlanEnv::of(&d, &m);
        let obs = ObstacleChecker::new(&obs_env, &tool, 0.0, 15.0);
        let trans = select_transition(
            [10.0, 2.0, -2.0],
            [10.3, 2.0, -2.0],
            true,
            0.45 * 0.45,
            0.0,
            15.0,
            2.0,
            &boundary,
            &geo,
            &tool,
            &cost,
            &obs,
            &stock,
            true,
            &mut scratch,
        )
        .unwrap();
        let trans = trans.path();
        assert!(
            trans.segs.iter().all(|s| {
                let has_xy = dist2_xy([s.from[0], s.from[1]], [s.to[0], s.to[1]]) > 1e-12;
                !has_xy || (s.from[2] > 0.0 && s.to[2] > 0.0)
            }),
            "legacy link with shank rubbing walls must refuse below-stock XY traverse, got {:?}",
            trans.segs
        );

        // Missing machine dimensions (machine.x = 0 or data.machine = None) must refuse legacy short links!
        let mut d_bad = d.clone();
        m.x = 0.0;
        d_bad.machine.as_mut().unwrap().x = 0.0;
        let obs_bad_env = crate::toolpath::input::PlanEnv::of(&d_bad, &m);
        let obs_bad = ObstacleChecker::new(&obs_bad_env, &test_tool(), 0.0, 15.0);
        let trans_bad = select_transition(
            [10.0, 2.0, -0.5],
            [10.3, 2.0, -0.5],
            true,
            0.45 * 0.45,
            0.0,
            15.0,
            2.0,
            &boundary,
            &geo,
            &test_tool(),
            &cost,
            &obs_bad,
            &stock,
            true,
            &mut scratch,
        )
        .unwrap();
        assert!(
            matches!(trans_bad, Transition::UnverifiedRetract(_)),
            "unknown machine travel must give an unverified retract, never a validated transition"
        );
        let trans_bad = trans_bad.path();
        assert!(
            trans_bad
                .segs
                .iter()
                .any(|s| s.rapid && (s.to[2] - 15.0).abs() < 1e-6),
            "unknown machine dims must refuse legacy link and fall back to FullRetract"
        );
        d_bad.machine = None;
        let default_m = Machine::default();
        let obs_none_env = crate::toolpath::input::PlanEnv::of(&d_bad, &default_m);
        let obs_none = ObstacleChecker::new(&obs_none_env, &test_tool(), 0.0, 15.0);
        assert!(
            !obs_none.obstacles_known,
            "missing data.machine must mark obstacles unknown"
        );
    }

    fn retract_case(
        d: &ProjectData,
        m: &Machine,
        tool: &Tool,
        sz: f64,
        cur: [f64; 3],
        entry: [f64; 3],
    ) -> Result<Transition, TransitionFailure> {
        let geo = ToolGeo::new(tool);
        let obs_env = crate::toolpath::input::PlanEnv::of(d, m);
        let obs = ObstacleChecker::new(&obs_env, tool, 0.0, sz);
        let cost = MotionCost::new(
            &crate::toolpath::input::MotionEnv::of(m),
            tool,
            0.0,
            sz,
            2.0,
        );
        let s = S as i64;
        let all: Path = vec![[0, 0], [120 * s, 0], [120 * s, 120 * s], [0, 120 * s]];
        let boundary = Boundary::new(&[all]);
        let stock = StockEvidence::new();
        let mut scratch = Vec::new();
        select_transition(
            cur,
            entry,
            true,
            0.45 * 0.45,
            0.0,
            sz,
            2.0,
            &boundary,
            &geo,
            tool,
            &cost,
            &obs,
            &stock,
            true,
            &mut scratch,
        )
    }

    /// The full-retract fallback is a `ValidatedTransition` only when proven: lift, traverse and
    /// approach are checked; the rapid approach stops above the stock.
    #[test]
    fn full_retract_validated_with_known_machine() {
        let (d, m) = test_project_and_machine();
        let t = retract_case(
            &d,
            &m,
            &test_tool(),
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 60.0, -1.0],
        )
        .unwrap();
        let Transition::Validated(v) = &t else {
            panic!("known safe retract must validate, got {t:?}")
        };
        let p = v.path();
        assert!(p.segs.iter().all(|s| !s.rapid
            || s.to[2].min(s.from[2]) >= 0.0
            || (s.to[0] == s.from[0] && s.to[1] == s.from[1] && s.to[2] > s.from[2])));
        assert!(
            (p.end[2] - APPROACH_CLEARANCE).abs() < 1e-9,
            "approach rapid stops {APPROACH_CLEARANCE} mm above the stock"
        );
    }

    /// Unknown machine information is kept apart from a known unsafe configuration.
    #[test]
    fn full_retract_unknown_machine_is_unverified_not_validated() {
        let (mut d, _) = test_project_and_machine();
        d.machine = None;
        let t = retract_case(
            &d,
            &Machine::default(),
            &test_tool(),
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 60.0, -1.0],
        )
        .unwrap();
        assert!(matches!(t, Transition::UnverifiedRetract(_)), "got {t:?}");
    }

    /// Known unsafe configurations and collisions on the retract path are structured failures.
    #[test]
    fn full_retract_known_hazards_fail_with_structured_reason() {
        let (d, m) = test_project_and_machine();
        let tool = test_tool();

        // Stock 15 + safe Z 70 > Z travel 80.
        let e =
            retract_case(&d, &m, &tool, 70.0, [10.0, 10.0, -1.0], [60.0, 60.0, -1.0]).unwrap_err();
        assert!(
            matches!(
                e.hazard,
                RetractHazard::Config(obstacles::ConfigViolation::SafeZBeyondTravel { .. })
            ),
            "{e:?}"
        );
        assert!(e.to_string().contains("Z travel"), "{e}");

        // Entry outside the machine's X travel.
        let mut m_small = m.clone();
        m_small.x = 50.0;
        let mut d_small = d.clone();
        d_small.machine = Some(m_small.clone());
        let e = retract_case(
            &d_small,
            &m_small,
            &tool,
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 60.0, -1.0],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::OutsideTravel { .. }),
            "{e:?}"
        );

        // A clamp taller than safe Z across the traverse, cut too far apart for any low link.
        let mut d_clamp = d.clone();
        d_clamp.clamps.push(Clamp {
            x: 30.0,
            y: 0.0,
            w: 5.0,
            h: 120.0,
            height: 20.0,
        });
        let e = retract_case(
            &d_clamp,
            &m,
            &tool,
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 10.0, -1.0],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::ClampCutter { clamp: 0 }),
            "{e:?}"
        );
        // Invalid geometry must prevent certification even when it precedes a real obstacle.
        let mut mixed = d_clamp.clone();
        let mut invalid = mixed.clamps[0].clone();
        invalid.w = 0.0;
        mixed.clamps.insert(0, invalid);
        let e = retract_case(
            &mixed,
            &m,
            &tool,
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 10.0, -1.0],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::InvalidClamp { clamp: 0 }),
            "{e:?}"
        );

        // The clamp is known geometry: it fails even when machine travel is unknown.
        d_clamp.machine = None;
        let e = retract_case(
            &d_clamp,
            &Machine::default(),
            &tool,
            10.0,
            [10.0, 10.0, -1.0],
            [60.0, 10.0, -1.0],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::ClampCutter { clamp: 0 }),
            "{e:?}"
        );

        // Holder known, stick-out (3 mm) shorter than the entry depth (4 mm).
        let mut m_h = m.clone();
        m_h.holder_on = true;
        m_h.holder = Some(30.0);
        let mut stubby = tool.clone();
        stubby.stick = 3.0;
        let e = retract_case(
            &d,
            &m_h,
            &stubby,
            10.0,
            [10.0, 10.0, 0.5],
            [60.0, 60.0, -4.0],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::InsufficientStickout { .. }),
            "{e:?}"
        );
    }

    /// Low links share the retract's XY path and clamps stand on the stock, so a clamp that blocks
    /// the retract blocks every link too: the failure is not hidden behind a short link.
    #[test]
    fn clamp_blocking_retract_also_blocks_short_link() {
        let (mut d, m) = test_project_and_machine();
        d.clamps.push(Clamp {
            x: 0.0,
            y: 40.0,
            w: 120.0,
            h: 5.0,
            height: 20.0,
        });
        // Body radius 8.025: y = 32.5 is 7.5 mm from the clamp.
        let e = retract_case(
            &d,
            &m,
            &test_tool(),
            10.0,
            [50.0, 32.5, -0.5],
            [50.3, 32.5, -0.5],
        )
        .unwrap_err();
        assert!(
            matches!(e.hazard, RetractHazard::ClampCutter { clamp: 0 }),
            "{e:?}"
        );
    }
}
