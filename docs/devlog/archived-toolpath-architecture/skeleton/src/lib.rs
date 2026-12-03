//! Skeleton of the strategy pipeline for PutiaCNC, compiled against `putiacnc-core` 0.8.0.
//!
//! ```text
//! ProjectData ─► geom::GeometrySet ─┐
//!                                   ├─► dyn DynStrategy::plan_value ─► toolpath::Toolpath ─► lower::lower ─► program::Program ─► Post ─► text
//! ProjectData ─► MachiningContext ──┘        (registry, by op kind)        (pure data)          (the one emitter)   (existing IR)
//! ```
//!
//! Boundaries: a strategy sees only `MachiningContext` + `GeometrySet` + its own typed params, and returns a `Toolpath` and
//! structured `Diagnostic`s. It never sees `ProjectData`, the post, the program, egui or the locale.
pub mod context;
pub mod diag;
pub mod geom;
pub mod lower;
pub mod post;
pub mod strategies;
pub mod strategy;
pub mod toolpath;

#[cfg(test)]
mod tests;
