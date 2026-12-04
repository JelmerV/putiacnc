//! Built-in strategies. Adding one: a module here and one `register` line in `builtin`. Nothing else in the pipeline changes.
pub mod drill;
pub mod vcarve_mat;

use crate::strategy::StrategyRegistry;

pub fn builtin(axis: impl vcarve_mat::MedialAxis) -> StrategyRegistry {
    let mut r = StrategyRegistry::default();
    r.register(drill::Drill).expect("unique id");
    r.register(vcarve_mat::VCarveMat { axis }).expect("unique id");
    r
}
