//! A generator note: what the generator says about the job, typed (`Output.notes`). `text` is the sentence the generator has always
//! written (with its `⚠ ` sign and its `Op 3: ` prefix), so the golden `.notes.txt` files stay byte for byte; the rest is for the
//! program: the level, the operation it is about, and a code for the notes the program acts on.
use crate::i18n::tr_f;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteLevel {
    Info,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteCode {
    /// An operation has no shapes (`pieces` and `split` leave these out).
    NoShapes,
    /// An operation cuts deeper than the stock is thick (the toolpath checks say it too).
    DepthExceedsStock,
    /// Shapes reach beyond the stock (`checks::drawing` says it in Design).
    OutsideStock,
    /// The stock is larger than the machine's work area (`checks::drawing` says it in Design).
    StockExceedsMachine,
    /// Shapes that no operation cuts (`checks::drawing` says it in Design).
    NoOperation,
    /// Feeds or speeds held to the machine's limits.
    MachineLimits,
    /// Anything else: the text says it.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub level: NoteLevel,
    /// The operation's position, as in `Move::op` and `checks::Finding::op`; `None` for the job as a whole.
    pub op: Option<usize>,
    pub code: NoteCode,
    pub text: String,
}

impl Note {
    pub fn info(text: impl Into<String>) -> Self {
        Note {
            level: NoteLevel::Info,
            op: None,
            code: NoteCode::Other,
            text: text.into(),
        }
    }
    pub fn warning(text: impl Into<String>) -> Self {
        Note {
            level: NoteLevel::Warning,
            op: None,
            code: NoteCode::Other,
            text: text.into(),
        }
    }
    pub fn code(mut self, code: NoteCode) -> Self {
        self.code = code;
        self
    }
    pub fn op(mut self, k: usize) -> Self {
        self.op = Some(k);
        self
    }

    /// A note of operation `k` as the strategies write it (`{pre}…`, `⚠ {pre}…`): they write one sentence per finding and sign a
    /// warning with `⚠ `, so the level is the sign this program's own sentence starts with. The two notes the program acts on are
    /// told apart by building the same sentence.
    pub fn of_op(k: usize, text: String) -> Self {
        let pre = format!("Op {}: ", k + 1);
        let code = if text == no_shapes_note(k) {
            NoteCode::NoShapes
        } else if text == depth_note(&pre) {
            NoteCode::DepthExceedsStock
        } else {
            NoteCode::Other
        };
        Self::signed(text).code(code).op(k)
    }

    /// A note from the post or the read-back checker, which write sentences only: a warning when it carries the `⚠ ` sign.
    pub fn signed(text: String) -> Self {
        if text.starts_with('⚠') {
            Self::warning(text)
        } else {
            Self::info(text)
        }
    }

    /// The text without the `⚠ ` sign and the `Op 3: ` prefix (the GUI names the operation itself).
    pub fn plain(&self) -> &str {
        let t = self.text.strip_prefix("⚠ ").unwrap_or(&self.text);
        match self.op {
            Some(k) => t.strip_prefix(&format!("Op {}: ", k + 1)).unwrap_or(t),
            None => t,
        }
    }
}

impl std::ops::Deref for Note {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// The note for an operation without shapes.
pub fn no_shapes_note(k: usize) -> String {
    tr_f("Op {n} has no shapes.", &[("n", &(k + 1))])
}

/// The note for an operation deeper than the stock (`pre` is `Op 3: `).
pub fn depth_note(pre: &str) -> String {
    tr_f("⚠ {pre}depth exceeds stock thickness.", &[("pre", &pre)])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_note_keeps_its_text_and_knows_its_operation() {
        let n = Note::of_op(2, depth_note("Op 3: "));
        assert_eq!(
            (n.level, n.op, n.code),
            (NoteLevel::Warning, Some(2), NoteCode::DepthExceedsStock)
        );
        assert_eq!(n.text, "⚠ Op 3: depth exceeds stock thickness.");
        assert_eq!(n.plain(), "depth exceeds stock thickness.");
        let e = Note::of_op(0, no_shapes_note(0));
        assert_eq!((e.level, e.code), (NoteLevel::Info, NoteCode::NoShapes));
        assert_eq!(format!("{e}"), "Op 1 has no shapes.");
        assert!(e.contains("no shapes"), "a note reads as its text");
    }
}
