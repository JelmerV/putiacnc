# AGENTS.md

PutiaCNC fork (JelmerV/putiacnc, app id `io.github.jelmerv.putiacnc`): 2.5D CAM in Rust. Core crate (`src/`, lib
`putiacnc_core`, CLI `putia-gcode`) and the egui desktop app (`gui/`, binary `putiacnc`). The sprints, their specs and their
status: `docs/devlog/README.md`. Read `ARCHITECTURE.md` and `docs/testing.md` before changing generation code.

## Build and test

Needs Rust 1.89+ (`rust-version` in `Cargo.toml`). The core is pure Rust: no C or C++ compiler is needed.
On Linux the GUI also needs the window libraries CI installs:
`libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgl1-mesa-dev`,
plus `libssl-dev` and `pkg-config` for OpenSSL, which `openssl-sys` builds because `gui/Cargo.toml` uses
`ureq` with the `native-tls` feature. `.github/ci/install-linux-deps.sh` is the source of truth for that list.
To *run* the GUI (screenshots under Xvfb) it also needs `libxkbcommon-x11-0`; without it the app panics at start
with "Library libxkbcommon-x11.so could not be loaded" (`scripts/shot.sh` then fails and prints that output).

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```

Narrower loops while working. Run them from the repository root without `-p putiacnc-core`: `default-members` makes a plain
command select the whole workspace, so it reuses what `cargo test --workspace` built, while `-p putiacnc-core` resolves fewer
dependency features and builds part of the dependencies and the core a second time (about a minute the first time). Times are
for a 4-core cloud session after `scripts/agent-setup.sh`, with one function added to `src/lib.rs` before each command:

| Command | What it checks | After an edit to the core |
|---|---|---:|
| `cargo check` | the whole workspace compiles | 3 s |
| `cargo test --lib` | the core's unit tests (685) | 6 s |
| `cargo test --test integration cli::` | one file of `tests/` (here `tests/cli.rs`): a module of the `integration` binary | 9 s |
| `cargo test --test integration golden::` | the G-code snapshots in `tests/data` and the matrix in `tests/golden` | 29 s |
| `cargo test -p putiacnc-gui` | the GUI's tests; only when `gui/` (or what it shows) changed | 43 s |
| `cargo clippy --all-targets -- -D warnings` | Clippy as CI runs it | 8 s |
| `cargo nextest run` | every test, in parallel, as CI runs them (`.config/nextest.toml`; install with `cargo install cargo-nextest --locked`) | 80 s |
| `cargo test` | every test, one binary after another | 85 s |

```bash
cargo run --bin putia-gcode -- tests/data/two_ops_toolchange.project.json -o /tmp/out.nc
```

An edit to a file in `tests/` only rebuilds the `integration` binary (1 s). The integration tests are one binary, `integration`
(`tests/main.rs` declares each file as a module); `tests/i18n.rs` is its own binary because it changes the language of the
whole process. Filter by module: `cargo test --test integration tx35::write_the_comparison_project -- --ignored`.

**Cloud sessions.** `scripts/agent-setup.sh` installs the Linux packages (`.github/ci/install-linux-deps.sh`, plus what
`scripts/shot.sh` needs), fetches the crates and builds every test target and the check and Clippy metadata (about 4.5 minutes
on 4 cores). Use it as the cloud environment's setup script, which runs as root in the folder that holds the checkout, before
the session starts:

```bash
if [ -d putiacnc ]; then (cd putiacnc && bash scripts/agent-setup.sh); fi
```

Without it, the first test command of a fresh checkout builds from nothing (`cargo test --test integration golden::`: 101 s,
`cargo test --workspace --no-run`: about 3.5 minutes); with it, the first command after an edit takes the times above. The
build profile is in `Cargo.toml`, the same as CI's, so the build CI or the setup made is reused.

CI (`.github/workflows/ci.yml`) runs every command with `--locked` (dependencies pinned to `Cargo.lock`). Three Linux jobs run
side by side (`.github/ci/README.md`):

- `core`: `cargo nextest run --profile ci --workspace --lib --bin putia-gcode --bin putia-i18n --test integration --test i18n`,
  then the doc tests `cargo test --workspace --doc`.
- `gui`: `cargo nextest run --profile ci --workspace --bin putiacnc`.
- `clippy`: `cargo clippy --locked --workspace --all-targets -- -D warnings`.

All of these checks, and the Windows build and smoke job, must pass before a merge. `cargo test --workspace` runs the same
tests locally.

## Working rules

- **Never update golden files without stating why.** `UPDATE_SNAPSHOTS=1` (and any later `tests/golden/` regeneration)
  is only for intended output changes. Read `git diff tests/data` line by line and put the reason for every changed
  snapshot in the commit message. An unexplained golden change is a bug.
- **Core logic lives in `src/` with a test.** Anything that decides G-code, geometry, tool numbers or post behaviour
  goes in the core crate with a unit or integration test, not in `gui/`. The GUI only displays and edits.
- `verify`/`replay` stay independent of `toolpath` and of the posts: they read the final text. Do not share code
  between them (see `ARCHITECTURE.md`); `tests/independence.rs` fails on a path into either from `verify`, `replay`, `crosscheck`
  or `moves`.
- Fixtures in `tests/data/tx35/` (VCarve post and its output, CRLF) are reference inputs: never edit them.
- **No legacy readers.** Settings from before v0.8.0 are not converted: an old project opens but its machine is chosen again,
  an old `machines.json` is not read, and a machine's post is only `"builtin:<name>"` or `"local"` (see the devlog,
  `docs/devlog/post-processors-and-machines/phase-4c-machine-manager.md`, "After the sprint"). Do not add a reader that turns an
  old value into a current one; refuse it with a message that names it.
- **No parity with the old browser app, no backwards compatibility.** Matching the browser (JavaScript) app is not a goal anywhere in
  the code, and compatibility with older versions may be dropped. Comments saying "like the browser app" describe history, not a requirement.
- Phases of a sprint land in order, each only when the gate its spec gives passes.
- Each sprint has its own folder in `docs/devlog/`, and each phase of it writes its log there as a new file (the post-processor
  and machine work: `docs/devlog/post-processors-and-machines/`; conventions in `docs/devlog/README.md`).
- **Rust standards & verification policy.** Follow [`docs/engineering/rust-standards.md`](docs/engineering/rust-standards.md)
  (standard `rustfmt` on new/refactored files, narrow visibility, no new production `.unwrap()`/`.expect()` or blanket
  lint allows, `Document` as sole writer, no new `&mut App` allowlist growth, justified dependencies with `rhai` pinned)
  and [`docs/engineering/testing-and-performance.md`](docs/engineering/testing-and-performance.md) (exact-SHA integration
  gates, golden immutability, reproducible `--release` benchmarks, and PR evidence checklist).

## Testing like the end user

Test efficiently, but to the level a user would hit it. In this order:

1. **Unit / integration tests** for the logic (`cargo test`), including the case that failed.
2. **CLI flow**: run `putia-gcode` on a real project (`tests/data/*.project.json`, `examples/projects/`), read the
   G-code it writes, and for TX-35 work diff it against `tests/data/tx35/vcarve/*.nc`. Check the exit code and the
   `note:` lines, not just that a file appeared.
3. **UI**: build the app (`cargo build -p putiacnc-gui`) and look at the affected window with `scripts/shot.sh`
   (Xvfb + ImageMagick, no screen needed; see `docs/testing.md` for options and `PUTIACNC_*` variables). Open the
   screenshot and check it. `shot.sh` exits non-zero and writes no picture when the app dies or the window never
   draws, so a missing picture is a failure, never a pass. Use `scripts/shot-sweep.py` when a change touches many windows.

Report what was run and what was seen; say plainly if a step was skipped.
