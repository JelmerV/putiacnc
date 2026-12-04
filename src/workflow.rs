//! The three steps of a job, `Design` → `Operations` → `Export`, and what each step has: which side panels, whether toolpaths
//! are generated, and which step an action belongs to. The GUI asks these; nothing here knows about the interface.

/// One step of the workflow, shown as the centred tabs of the header bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Step {
    /// Drawing and job setup (machine, stock).
    #[default]
    Design,
    /// Operations, tabs, start points and clamps on the drawing.
    Operations,
    /// The 3D simulation, checks and the G-code.
    Export,
}

/// Every step, in order.
pub const STEPS: [Step; 3] = [Step::Design, Step::Operations, Step::Export];

impl Step {
    /// The name kept in `workspaces.json` and the settings, and read by `PUTIACNC_STEP`.
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Design => "design",
            Step::Operations => "operations",
            Step::Export => "export",
        }
    }
    /// Reads `as_str`'s names; anything else (an old or damaged value) is `Design`.
    pub fn parse(s: &str) -> Step {
        match s.trim().to_ascii_lowercase().as_str() {
            "operations" => Step::Operations,
            "export" => Step::Export,
            _ => Step::Design,
        }
    }
    /// The label key of the step's tab (translated where shown).
    pub fn label(self) -> &'static str {
        match self {
            Step::Design => crate::i18n::n_("Design"),
            Step::Operations => crate::i18n::n_("Operations"),
            Step::Export => crate::i18n::n_("Export"),
        }
    }
}

/// The step an action belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepOf {
    Design,
    Operations,
    Export,
    /// Works in every step without switching.
    Any,
}

/// The step to switch to before running an action of `of` while in `now`: `Some` when the action belongs to another step.
pub fn step_for(of: StepOf, now: Step) -> Option<Step> {
    let want = match of {
        StepOf::Design => Step::Design,
        StepOf::Operations => Step::Operations,
        StepOf::Export => Step::Export,
        StepOf::Any => return None,
    };
    (want != now).then_some(want)
}

/// Whether toolpaths are generated in `step` (`Design` pauses generation, from phase 4).
pub fn generates(step: Step) -> bool { step != Step::Design }

/// The side panels `step` has: (left, right). The user's toggles can hide one of these, never show another.
pub fn panels(step: Step) -> (bool, bool) {
    match step {
        Step::Design => (true, false),
        Step::Operations => (true, true),
        Step::Export => (false, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_unknown_reads_as_design() {
        for s in STEPS { assert_eq!(Step::parse(s.as_str()), s); }
        assert_eq!(Step::parse(" Export "), Step::Export);
        for old in ["", "split", "preview", "3d", "ops"] { assert_eq!(Step::parse(old), Step::Design, "{old}"); }
        assert_eq!(Step::default(), Step::Design);
    }

    #[test]
    fn an_action_of_another_step_switches_and_any_never_does() {
        assert_eq!(step_for(StepOf::Design, Step::Operations), Some(Step::Design));
        assert_eq!(step_for(StepOf::Export, Step::Design), Some(Step::Export));
        assert_eq!(step_for(StepOf::Operations, Step::Operations), None);
        for s in STEPS { assert_eq!(step_for(StepOf::Any, s), None); }
    }

    #[test]
    fn design_pauses_generation() {
        assert!(!generates(Step::Design));
        assert!(generates(Step::Operations) && generates(Step::Export));
    }

    #[test]
    fn each_step_has_its_panels() {
        assert_eq!(panels(Step::Design), (true, false));
        assert_eq!(panels(Step::Operations), (true, true));
        assert_eq!(panels(Step::Export), (false, true));
    }
}
