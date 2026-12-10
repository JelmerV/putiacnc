# Phase 1: crates, binaries and imports

[Index](README.md) · previous: [Phase 0](phase-0-guards-and-audit.md) · next: [Phase 2](phase-2-identity-formats-and-import.md)

The crates, binaries and every path that names them now say PatioCNC: `patiocnc-core` (lib `patiocnc_core`) and `patiocnc-gui`,
the binaries `patiocnc`, `patio-gcode` and `patio-i18n`. Nothing the program does changed: no golden file moved
(`git diff --stat ca92cd4 7b6aa61 -- tests/data tests/golden` is empty), so every snapshot program is byte for byte what it was.
Landed in commit `7b6aa61` of the phases 1–4 PR.

## What moved where

- `Cargo.toml`, `gui/Cargo.toml`: package names `patiocnc-core` / `patiocnc-gui`, lib `patiocnc_core`, bin `patiocnc`;
  `Cargo.lock` follows.
- `src/bin/putia-gcode.rs` → `src/bin/patio-gcode.rs`, `src/bin/putia-i18n.rs` → `src/bin/patio-i18n.rs` (`git mv`).
- `putiacnc_core::` → `patiocnc_core::` in `src/`, `gui/src/`, `tests/`, `examples/`; `CARGO_BIN_EXE_patio-gcode` in
  `tests/cli.rs` and `tests/tx35.rs`; the build line in `gui/src/walkthrough.rs`; the path lists in `tests/persist_lint.rs` and
  `gui/src/app_lint.rs`.
- In the same commit, so the required check keeps working (step 5b): `.github/workflows/*.yml` build and test lines,
  `.github/ci/summarize-tests.py` and its test, `scripts/agent-setup.sh`, and the commands in `AGENTS.md`, `docs/testing.md` and
  `docs/engineering/*.md`.

## Decisions / deviations from the spec

- The package descriptions ("PutiaCNC desktop app") and other prose waited for phase 4, as the spec says.

## Gate: what was run

- `cargo test --test integration golden::` passed with no snapshot change; `git diff tests/data tests/golden` empty.
- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- The full `cargo test --workspace --locked` run on this commit stopped at `tests/i18n.rs` ("template out of date"), but the
  cause was the phase-2 file `src/legacy.rs`, already in the working tree and scanned by the extractor; with it moved aside the
  template had no diff. That run did not reach the GUI tests, so the full gate for phases 1–4 is the one run on the PR's final
  commit (see the [phase 4 log](phase-4-packaging-ci-and-docs.md)).

## Traps for the next phase

- `tests/i18n.rs` scans every `.rs` file in the tree, untracked ones too: keep scratch Rust files out of the checkout.
