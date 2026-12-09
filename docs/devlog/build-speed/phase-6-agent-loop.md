# Phase 6: the loop for remote agents

[Index](README.md) · previous: [Phase 5](phase-5-slow-tests.md) · next: [Phase 7](phase-7-windows-fixes.md)

A fresh cloud session can now be prepared before the agent starts (`scripts/agent-setup.sh`), plain commands in the root reuse
the workspace build instead of rebuilding part of it (`default-members`), and `AGENTS.md` lists the quickest correct command for
each kind of change with its time.

## What changed

- `Cargo.toml`: `default-members = [".", "gui"]`. In a workspace with a root package, a command without `-p`/`--workspace`
  selects only that package; its dependencies then resolve fewer features than in the workspace (phase 5) and build again. In a
  fresh clone after the setup, the first `cargo test -p putiacnc-core --lib` took 78 s and the first `cargo test --test
  integration golden::` 69 s; with `default-members`, `cargo test --lib` and the same golden command take 6 s and 31 s (most of it running the tests).
  `resolver.feature-unification = "workspace"` would fix it for `-p` too, but Cargo 1.97 still needs `-Zfeature-unification`.
- `scripts/agent-setup.sh`: the Linux packages (`.github/ci/install-linux-deps.sh` plus `libxkbcommon-x11-0`, `xvfb`,
  `imagemagick` for `scripts/shot.sh`; `AGENT_SETUP_SKIP_APT=1` skips them, and it works as root without `sudo`), `cargo fetch
  --locked`, `cargo test --workspace --no-run --locked`, `cargo check --workspace` and `cargo clippy --workspace --all-targets`.
  For the cloud environment's setup script: `if [ -d putiacnc ]; then (cd putiacnc && bash scripts/agent-setup.sh); fi`.
- `AGENTS.md`, "Narrower loops": the table below, why not `-p putiacnc-core`, and the setup.

## Decisions

- No SessionStart hook in `.claude/settings.json`: a hook runs at the start of every session, including local ones, and would
  hold each start for minutes (and run `apt-get`). The environment's setup script runs once per fresh container, before the
  session.
- The setup builds the check and Clippy metadata too (`cargo check` and `cargo clippy` keep their own), so the first of each
  after an edit is incremental.

## Timing

A fresh clone on the phase 0 machine (4 cores), crates already downloaded, apt skipped.

| | time |
|---|---:|
| without setup: first command, `cargo test --test integration golden::` (build core + integration binary, run) | 101 s |
| `scripts/agent-setup.sh` (fetch, test build, check, Clippy) | 265 s |
| with setup: the same first command | 31 s (the tests' own run time) |

Each command after an edit to `src/lib.rs` (one function appended), with the setup done:

| command | after an edit to the core |
|---|---:|
| `cargo check` | 2.6 s |
| `cargo test --lib` (685 tests) | 6.1 s |
| `cargo test --test integration cli::` | 9.1 s |
| `cargo test --test integration golden::` | 28.8 s |
| `cargo test -p putiacnc-gui` | 43.3 s |
| `cargo clippy --all-targets -- -D warnings` | 7.6 s |
| `cargo nextest run` | 79.8 s |
| `cargo test` | 84.9 s |
| `cargo check` after an edit to `gui/src/main.rs` | 2.3 s |
| `cargo test --test integration wcs::` after an edit to `tests/wcs.rs` | 1.2 s |

`target/` after the setup and these runs: 4.6 GB. Before this sprint, with plain `cargo test` settings, a fresh checkout's first
`cargo test --workspace --no-run` took 129 s and an edit to the core 39 s before any test ran (phase 0).
