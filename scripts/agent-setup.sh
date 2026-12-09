#!/usr/bin/env bash
# Prepares a fresh Linux checkout for an agent's edit, build and test loop: the system libraries the app needs, the crates,
# and a build of every test target, so the agent's first `cargo test` or `cargo check` only rebuilds what it changed.
#
#   bash scripts/agent-setup.sh            # from the repository root, or as a cloud environment's setup script
#   AGENT_SETUP_SKIP_APT=1 bash scripts/agent-setup.sh   # the libraries are already installed (or no sudo)
#
# The build profile comes from Cargo.toml, the same as CI's, so a CI-shaped target/ is reused. Safe to run again.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ -z ${AGENT_SETUP_SKIP_APT:-} ]]; then
  # The libraries CI builds against, and libxkbcommon-x11-0 and Xvfb to run the app for scripts/shot.sh.
  if [[ $(id -u) -eq 0 ]] && ! command -v sudo >/dev/null; then
    apt-get() { command apt-get "$@"; }
    sudo() { "$@"; }
    export -f sudo apt-get
  fi
  bash .github/ci/install-linux-deps.sh libxkbcommon-x11-0 xvfb imagemagick
fi

cargo fetch --locked
# Every test target of the workspace (the core's library and bins, the integration and i18n binaries, the GUI's tests).
cargo test --workspace --locked --no-run
# cargo check and cargo clippy keep their own metadata: build both, so the first of each after an edit is quick.
cargo check --workspace --locked --quiet
cargo clippy --workspace --all-targets --locked --quiet
echo "agent-setup: ready; see AGENTS.md (Narrower loops) for the commands to use while editing."
