# Phase 1 — editing, discovery and review

[index](README.md) · [spec](spec.md) · next: [phase 2](phase-2-findability.md)

Implemented all ten usability improvements in separate commits. Existing operation membership, generation, undo and export-writing paths remain the underlying actions. The gate is passing workspace and focused regression tests, Clippy with warnings denied, a real CLI generation and a native workflow check.

## Decisions

- Hover and movement guides are transient GUI state. Alignment decisions and cutting cues live in core and have tests.
- Presets preserve reusable machining settings and cutters, strip project-specific geometry anchors, and create new operation references. Existing cutter definitions are preserved when IDs conflict; equivalent imported cutters are reused.
- Export review uses the existing warning acknowledgement and file-writing behavior.
- egui releases text focus before Escape reaches canvas shortcuts. A numeric-editor frame marker keeps that Escape with the editor; a real-selection-bar regression and native retest cover the failure.
- Start labels are separated when shared geometry puts them at the same location.

## Gate and validation

The [walkthrough and validation record](../../ux-followups.md) lists the exercised flows and tests. The initial full workspace run passed, then focused regression tests were rerun after UI findings. Clippy passed with warnings denied. CLI output for the legacy two-operation fixture was 482 lines with the expected cutters, zero and tool-change instructions. Reference G-code snapshots were not regenerated.

The native file chooser could not be tested without a desktop file portal. Existing-file save and export review were exercised; integration tests cover export writing. New interface strings use the existing translation extraction and fallback mechanism; Italian review is still outstanding for the new strings.
