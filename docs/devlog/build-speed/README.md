# Devlog: build speed

Shorter PR checks and a faster edit, build and test loop for remote agents on Linux. The integration tests become one test
binary, the test build profile moves from CI's environment into `Cargo.toml`, CI runs the tests with cargo-nextest on one runner
and Clippy on another, the slowest test is split, and cloud sessions get a setup script and a list of the quickest correct
commands. No G-code changes.

[Spec](spec.md) · phases: the table below.

| Phase | What it did | PR | Gate | Status |
|---|---|---|---|---|
| [0: baseline](phase-0-baseline.md) | CI job times over ten PR runs, cold and incremental builds, the 20 slowest tests | | nothing changed | done |
