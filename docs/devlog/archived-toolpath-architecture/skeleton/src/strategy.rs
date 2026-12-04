//! The strategy API: a typed trait for authors, an object-safe wrapper for the registry, and a descriptor the GUI, the checks and
//! the setup sheet read instead of matching `OpParams.kind` strings.
use crate::context::{MachiningContext, ToolShape};
use crate::diag::Diagnostics;
use crate::geom::GeometrySet;
use crate::toolpath::{ToolRole, Toolpath};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum StrategyError {
    UnknownKind(String),
    MissingTool(ToolRole),
    WrongTool { role: ToolRole, shape: ToolShape, accepts: &'static [ToolShape] },
    /// The operation's settings do not deserialize into the strategy's params.
    Params(String),
    BadParam { key: &'static str, why: &'static str },
    /// The geometry kernel (offset, boolean, medial axis) failed on this input.
    Geometry(String),
    NothingToCut,
    Cancelled,
}

impl std::fmt::Display for StrategyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{self:?}") }
}
impl std::error::Error for StrategyError {}

/// A tool the strategy uses and the shapes it accepts. Checked by the registry before `plan`, the same way for every strategy.
#[derive(Debug, Clone, Copy)]
pub struct ToolRequirement { pub role: ToolRole, pub accepts: &'static [ToolShape], pub required: bool }

/// The kind of a setting, for a generic form in the GUI and range checks.
#[derive(Debug, Clone, Copy)]
pub enum ParamKind {
    Length { min: f64, max: f64 },
    Percent { min: f64, max: f64 },
    Angle,
    Bool,
    Choice(&'static [&'static str]),
}

/// One setting. `key` is the JSON key in the operation (`OpParams` today), so the project file does not change.
#[derive(Debug, Clone, Copy)]
pub struct ParamField { pub key: &'static str, pub label: &'static str, pub help: &'static str, pub kind: ParamKind, pub optional: bool }

#[derive(Debug, Clone, Copy, Default)]
pub struct GeometryNeeds { pub closed: bool, pub open: bool, pub points: bool }

/// What a strategy is, as data: enough to list it, draw its card and check its tools without running it.
#[derive(Debug)]
pub struct StrategyDescriptor {
    /// The operation kind in the project file (`"type"`): `"pocket"`, `"vcarve"`… New strategies take new ids.
    pub id: &'static str,
    pub label: &'static str,
    pub geometry: GeometryNeeds,
    pub tools: &'static [ToolRequirement],
    pub params: &'static [ParamField],
}

/// Implemented by each strategy. Pure: same inputs, same `Toolpath`. No I/O, no globals, no locale.
pub trait ToolpathStrategy: Send + Sync + 'static {
    /// The strategy's own settings. Unknown keys are ignored, missing ones take `Default`.
    type Params: Serialize + DeserializeOwned + Default + Send + Sync;

    fn descriptor(&self) -> &'static StrategyDescriptor;

    fn plan(&self, ctx: &MachiningContext, geom: &GeometrySet, params: &Self::Params, diag: &mut Diagnostics) -> Result<Toolpath, StrategyError>;
}

/// Object-safe face of a strategy, for the registry. Implemented for every `ToolpathStrategy`.
pub trait DynStrategy: Send + Sync {
    fn descriptor(&self) -> &'static StrategyDescriptor;
    fn default_params(&self) -> serde_json::Value;
    fn plan_value(&self, ctx: &MachiningContext, geom: &GeometrySet, params: &serde_json::Value, diag: &mut Diagnostics) -> Result<Toolpath, StrategyError>;
}

impl<S: ToolpathStrategy> DynStrategy for S {
    fn descriptor(&self) -> &'static StrategyDescriptor { ToolpathStrategy::descriptor(self) }

    fn default_params(&self) -> serde_json::Value { serde_json::to_value(S::Params::default()).unwrap_or(serde_json::Value::Null) }

    fn plan_value(&self, ctx: &MachiningContext, geom: &GeometrySet, params: &serde_json::Value, diag: &mut Diagnostics) -> Result<Toolpath, StrategyError> {
        check_tools(ToolpathStrategy::descriptor(self), ctx)?;
        let p: S::Params = serde_json::from_value(params.clone()).map_err(|e| StrategyError::Params(e.to_string()))?;
        ctx.check_cancel()?;
        self.plan(ctx, geom, &p, diag)
    }
}

fn check_tools(d: &StrategyDescriptor, ctx: &MachiningContext) -> Result<(), StrategyError> {
    for req in d.tools {
        match ctx.tools.get(req.role) {
            None if req.required => return Err(StrategyError::MissingTool(req.role)),
            Some(t) if !req.accepts.contains(&t.shape) => return Err(StrategyError::WrongTool { role: req.role, shape: t.shape, accepts: req.accepts }),
            _ => {}
        }
    }
    Ok(())
}

/// The strategies this build knows, by operation kind. Built once at start; read-only afterwards (shared between threads).
#[derive(Default)]
pub struct StrategyRegistry { by_id: BTreeMap<&'static str, Box<dyn DynStrategy>> }

impl StrategyRegistry {
    pub fn register(&mut self, s: impl DynStrategy + 'static) -> Result<(), String> {
        let id = s.descriptor().id;
        if self.by_id.contains_key(id) { return Err(format!("two strategies with the id {id:?}")); }
        self.by_id.insert(id, Box::new(s));
        Ok(())
    }
    pub fn get(&self, id: &str) -> Result<&dyn DynStrategy, StrategyError> {
        self.by_id.get(id).map(|b| b.as_ref()).ok_or_else(|| StrategyError::UnknownKind(id.into()))
    }
    pub fn descriptors(&self) -> impl Iterator<Item = &'static StrategyDescriptor> + '_ { self.by_id.values().map(|s| s.descriptor()) }
}
