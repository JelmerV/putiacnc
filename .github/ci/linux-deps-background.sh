#!/usr/bin/env bash
# Installs the window libraries in the background while the toolchain and the cache restore run, then waits for them.
#
#   bash .github/ci/linux-deps-background.sh start DIR   # starts install-linux-deps.sh; its log and exit status go to DIR
#   bash .github/ci/linux-deps-background.sh wait DIR [SECONDS]   # waits (default 600 s) and fails on error or timeout
#
# `wait` fails when the installer exited non-zero, never wrote its status (killed), or is still running after SECONDS,
# and prints the end of its log. LINUX_DEPS_INSTALLER replaces the installer (the tests in test_ci_scripts.py use it).
set -euo pipefail

cmd=${1:?usage: linux-deps-background.sh start|wait DIR [SECONDS]}
dir=${2:?usage: linux-deps-background.sh start|wait DIR [SECONDS]}
installer=${LINUX_DEPS_INSTALLER:-"$(dirname "$0")/install-linux-deps.sh"}

case $cmd in
  start)
    mkdir -p "$dir"
    rm -f "$dir/apt.status" "$dir/apt.log"
    # The subshell records the installer's exit status, which a plain `&` would lose.
    nohup bash -c 'bash "$1" > "$2/apt.log" 2>&1; echo $? > "$2/apt.status.tmp"; mv "$2/apt.status.tmp" "$2/apt.status"' \
      _ "$installer" "$dir" > /dev/null 2>&1 &
    echo "linux-deps: installing in the background (pid $!), log in $dir/apt.log"
    ;;
  wait)
    limit=${3:-600}
    waited=0
    while [[ ! -f $dir/apt.status ]]; do
      if (( waited >= limit )); then
        echo "::error::installing the system libraries did not finish in ${limit}s"
        tail -n 40 "$dir/apt.log" 2>/dev/null || true
        exit 1
      fi
      sleep 1
      waited=$((waited + 1))
    done
    status=$(cat "$dir/apt.status")
    if [[ $status != 0 ]]; then
      echo "::error::installing the system libraries failed (exit status $status)"
      tail -n 40 "$dir/apt.log" 2>/dev/null || true
      exit 1
    fi
    echo "linux-deps: installed after waiting ${waited}s"
    ;;
  *)
    echo "usage: linux-deps-background.sh start|wait DIR [SECONDS]" >&2
    exit 2
    ;;
esac
