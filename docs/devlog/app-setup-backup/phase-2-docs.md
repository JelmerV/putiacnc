# Phase 2: the docs

The feature list, the sprint's pages and the devlog's table.

[Index](README.md) · [spec](spec.md) · previous: [phase 1](phase-1-app.md)

## What to do

- `docs/features.md`: a line about the backup in the section about the settings and the machines (the Data part of the Preferences
  window), saying what the file holds and that a restore replaces the setup and keeps the old one aside.
- `docs/devlog/app-setup-backup/README.md`: the phase table with the pull requests and the status; the "Where the code lives" table
  with the files that really landed.
- `docs/devlog/app-setup-backup/phase-0-core.md`, `phase-1-app.md`, `phase-2-docs.md`: each gets its "what was built" section (what
  moved where, the decisions that were taken, the gate and what was run, the tests added, the open problems and the traps for the next
  phase).
- `docs/devlog/README.md`: the sprint's row in the table.
- `CHANGELOG.md`: a line under the version that gets the feature (the maintainer decides which version; ask if it is not clear).

## The gate

- `cargo test --test docs_links` is green: every relative link points at a file that exists.
- The devlog's table lists the sprint with its status and its spec.

## Traps for the next phase

- The devlog's rules (`docs/devlog/README.md`): one file per phase, the links between them, the table in the sprint's README and the
  row in the devlog's README; the links are checked by `tests/docs_links.rs`.

## What was built

The feature list and Unreleased changelog describe the backup. The [sprint index](README.md) lists the implementation and provides
recovery instructions, component rules and limits. The [devlog table](../README.md) links to the sprint and PR. Relative links are
covered by the `docs_links` integration test.

## After PR #79 (8 Dec 2026)

Phases 0 and 1 had no "What was built" section. Their files now have one, written from the code as it stood at each phase's commit
(`005f149`, `aa55e7e`). The sprint README's "Where the code lives" table now lists every file PR #79 changed for the feature,
including the Italian texts, the restore lock, the startup recovery and the Windows CI step. No code changed.
