//! Structured diagnostics: a code and typed arguments, formatted by the front end in its language and units. Replaces
//! `Output.notes: Vec<String>` (translated prose that `gui/src/units.rs` re-parses to turn "12 mm" into inches).
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity { Info, Warning }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Arg {
    /// Millimetres: the front end writes mm or inches.
    Length(f64),
    Count(u64),
    Percent(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostic {
    /// Stable key, also the translation key: `"vcarve.depth_capped"`.
    pub code: String,
    pub severity: Severity,
    pub op: Option<usize>,
    pub args: Vec<(String, Arg)>,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Diagnostics { pub items: Vec<Diagnostic> }

impl Diagnostics {
    pub fn push(&mut self, op: usize, severity: Severity, code: &str, args: impl IntoIterator<Item = (&'static str, Arg)>) {
        self.items.push(Diagnostic { code: code.into(), severity, op: Some(op), args: args.into_iter().map(|(k, v)| (k.into(), v)).collect() });
    }
    pub fn warn(&mut self, op: usize, code: &str, args: impl IntoIterator<Item = (&'static str, Arg)>) { self.push(op, Severity::Warning, code, args) }
    pub fn info(&mut self, op: usize, code: &str, args: impl IntoIterator<Item = (&'static str, Arg)>) { self.push(op, Severity::Info, code, args) }
}
