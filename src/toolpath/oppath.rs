//! The operation's own toolpath (`OpPath`): labelled moves and markers before the emitter applies modal rules.
//!
//! All coordinates are in millimetres in stock coordinates (before work-zero offsets), feeds in mm/min,
//! and dwells in seconds.
use super::TabMark;
use crate::model::OpParams;
pub use crate::program::CommentKind;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Cancellation flag checked by strategies in long preparation loops.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn never() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }
    pub fn new() -> Self {
        Self::never()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    pub(crate) fn flag(&self) -> &AtomicBool {
        &self.0
    }
}

/// Failure of a strategy's `prepare` or `plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenError {
    Failed(String),
    Cancelled,
}

impl From<String> for GenError {
    fn from(s: String) -> Self {
        Self::Failed(s)
    }
}

/// What a strategy and its dressups decided for one operation, before the emitter applies modal rules.
#[derive(Debug, Clone)]
pub struct OpPath {
    pub items: Vec<Item>,
    /// Where the tool is after the last item (stock coordinates, mm), which must equal `Em.cur`.
    pub end: [f64; 3],
}

#[derive(Debug, Clone)]
pub enum Item {
    Move(Seg),
    Comment {
        kind: CommentKind,
        text: String,
    },
    /// Use the operation's tool `which` (0 its tool, 1 its second tool, 2 the relief's detail tool);
    /// the emitter writes the change, spindle start and wait. `safe_z`: stock coordinates, mm.
    Tool {
        which: u8,
        safe_z: f64,
    },
    /// An operator pause (`op_pause`): stop the spindle if it ran and emit `Stop` with `message`.
    Stop {
        message: String,
    },
    /// A requested dwell (a pen-down rest), seconds.
    Dwell {
        seconds: f64,
    },
}

/// One straight move in an `OpPath`. Packed so `Item` stays compact (48 bytes) on million-move jobs.
#[derive(Debug, Clone, Copy)]
pub struct Seg {
    to: [f64; 3],
    /// mm/min, already scaled (corner slowdown writes the slowed feed here).
    pub feed: f64,
    /// 1-based depth pass / stroke index, 0 = approach (`Em.pn`).
    pub pass: u32,
    /// Bitmask of axes explicitly given by the strategy (bit 0 = X, 1 = Y, 2 = Z).
    mask: u8,
    pub rapid: bool,
    pub kind: MoveKind,
    /// The levelling lap after ramped passes (`Em.lap`).
    pub lap: bool,
}

impl Seg {
    pub fn new(
        rapid: bool,
        to: [Option<f64>; 3],
        feed: f64,
        kind: MoveKind,
        pass: u32,
        lap: bool,
    ) -> Self {
        let mut vals = [0.0; 3];
        let mut mask = 0u8;
        for i in 0..3 {
            if let Some(v) = to[i] {
                vals[i] = v;
                mask |= 1 << i;
            }
        }
        Self {
            to: vals,
            feed,
            pass,
            mask,
            rapid,
            kind,
            lap,
        }
    }

    pub fn x(&self) -> Option<f64> {
        (self.mask & 1 != 0).then_some(self.to[0])
    }
    pub fn y(&self) -> Option<f64> {
        (self.mask & 2 != 0).then_some(self.to[1])
    }
    pub fn z(&self) -> Option<f64> {
        (self.mask & 4 != 0).then_some(self.to[2])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Approach,
    Plunge,
    Helix,
    Ramp,
    LeadIn,
    Cut,
    LeadOut,
    Link,
    TabUp,
    TabDown,
    Relief,
    Loop,
    Retract,
}

/// Planner-side builder for an `OpPath`: records labelled moves and tracks the tool's position,
/// pass number, pocket ring-linking state, tab marks and skipped-entry counts without touching `Em`.
pub(super) struct PathBuilder {
    pub(super) items: Vec<Item>,
    pub(super) cur: [f64; 3],
    pub(super) pn: u32,
    pub(super) oi: usize,
    pub(super) lap: bool,
    pub(super) last_ring: Option<(f64, Vec<[f64; 2]>)>,
    pub(super) link_ok: bool,
    pub(super) marks: Vec<TabMark>,
    pub(super) lead_skipped: usize,
    pub(super) helix_skipped: usize,
}

impl PathBuilder {
    pub(super) fn new(oi: usize, from: [f64; 3]) -> Self {
        Self {
            items: Vec::new(),
            cur: from,
            pn: 0,
            oi,
            lap: false,
            last_ring: None,
            link_ok: false,
            marks: Vec::new(),
            lead_skipped: 0,
            helix_skipped: 0,
        }
    }

    pub(super) fn rapid(&mut self, x: Option<f64>, y: Option<f64>, z: Option<f64>, kind: MoveKind) {
        if let Some(v) = x {
            self.cur[0] = v;
        }
        if let Some(v) = y {
            self.cur[1] = v;
        }
        if let Some(v) = z {
            self.cur[2] = v;
        }
        self.items.push(Item::Move(Seg::new(
            true,
            [x, y, z],
            0.0,
            kind,
            self.pn,
            self.lap,
        )));
    }

    pub(super) fn feed(
        &mut self,
        x: Option<f64>,
        y: Option<f64>,
        z: Option<f64>,
        fd: f64,
        kind: MoveKind,
    ) {
        if let Some(v) = x {
            self.cur[0] = v;
        }
        if let Some(v) = y {
            self.cur[1] = v;
        }
        if let Some(v) = z {
            self.cur[2] = v;
        }
        self.items.push(Item::Move(Seg::new(
            false,
            [x, y, z],
            fd,
            kind,
            self.pn,
            self.lap,
        )));
    }

    pub(super) fn op_comment(&mut self, text: String) {
        self.items.push(Item::Comment {
            kind: CommentKind::Operation,
            text,
        });
    }

    pub(super) fn tool(&mut self, which: u8, safe_z: f64) {
        self.items.push(Item::Tool { which, safe_z });
    }

    pub(super) fn dwell(&mut self, seconds: f64) {
        self.items.push(Item::Dwell { seconds });
    }

    /// Operator pause after an operation (`OpParams::pause`): lifts to `safe_z` and emits `Item::Stop`.
    pub(super) fn pause(&mut self, o: &OpParams, k: usize, safe_z: f64) {
        if let Some(msg) = &o.pause {
            let msg: String = msg
                .replace(['″', '"'], "in")
                .replace(['(', ')'], "-")
                .chars()
                .filter(|c| c.is_ascii() && !c.is_ascii_control())
                .collect::<String>()
                .trim()
                .chars()
                .take(80)
                .collect();
            self.rapid(None, None, Some(safe_z), MoveKind::Retract);
            let message = if msg.is_empty() {
                format!("Operation {} done: resume when ready", k + 1)
            } else {
                msg
            };
            self.items.push(Item::Stop { message });
        }
    }

    pub(super) fn finish(self) -> (OpPath, Vec<TabMark>, usize, usize) {
        (
            OpPath {
                items: self.items,
                end: self.cur,
            },
            self.marks,
            self.lead_skipped,
            self.helix_skipped,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seg_and_item_stay_compact() {
        assert!(
            std::mem::size_of::<Seg>() <= 48,
            "Seg is {} bytes",
            std::mem::size_of::<Seg>()
        );
        assert!(
            std::mem::size_of::<Item>() <= 56,
            "Item is {} bytes",
            std::mem::size_of::<Item>()
        );
    }
}
