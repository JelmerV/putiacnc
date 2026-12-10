# Build speed: spec

[Index](README.md)

Two users of the build matter, and both start with a cold or near-cold `target/`:

1. **The GitHub checks on a new PR** (`.github/workflows/ci.yml`): the `test` check (built from the Linux jobs) and
   `Build and smoke (windows-latest)`. Cut the time until a PR shows green or red.
2. **Remote agents** (cloud sessions on Linux) closing their edit, build and test loop: the first build of a fresh checkout, and
   each rebuild and focused test run after an edit.

The disk or filesystem of any local machine is out of scope. No test coverage is dropped: anything moved out of the PR checks
still runs somewhere (a nightly or `extended-fuzz.yml`), and the phase says where. No golden G-code changes.

## Phases

Each phase is measured, and kept only if its numbers justify it.

0. **Baseline**: the wall time of each CI job and step over the last ten PR runs, the rust-cache hit rate, a cold and
   incremental build on Linux, the 20 slowest tests with CI's settings and with plain `cargo test`.
1. **One integration test binary** instead of 62 (`autotests = false`, `tests/main.rs`); a test that changes process-wide state
   keeps its own binary.
2. **The build profile in `Cargo.toml`**, not in CI's environment, so an agent builds what CI builds. Compare optimised
   dependencies (`[profile.dev.package."*"] opt-level = 2`) with CI's workspace-wide opt-level 1.
3. **Linker**: confirm rust-lld on Linux; rust-lld for Windows debug builds, `link.exe` kept for releases.
4. **CI jobs**: cargo-nextest, build once and test in parallel or not, Clippy on its own runner, caches saved from `main`
   only; then, separately, a lighter run for Markdown-only PRs.
5. **The slowest tests**: faster where their size buys no coverage; sweeps to `#[ignore]` and a scheduled job.
6. **The agent loop**: the fastest correct commands in `AGENTS.md` with their times; a setup script for cloud sessions.
7. Two Windows-only failures that blocked a clean local run (a path compared as text, an `unused_mut`).

Done when `cargo test --workspace` and Clippy pass on Linux and the new CI passes on the PR, `git diff origin/main -- tests/data
tests/golden` shows no G-code or notes change, and this folder has the before-and-after numbers.
