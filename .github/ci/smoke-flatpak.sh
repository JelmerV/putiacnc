#!/usr/bin/env bash
set -euo pipefail

app=$1
output=$2
flatpak run --nosocket=wayland --socket=x11 \
  --env=PUTIACNC_SKIP_SETUP=1 --env=LIBGL_ALWAYS_SOFTWARE=1 "$app" > "$output/launch.log" 2>&1 &
pid=$!
trap 'flatpak kill "$app" 2>/dev/null || true; wait "$pid" 2>/dev/null || true' EXIT

for ((attempt=0; attempt<60; attempt++)); do
  if ! kill -0 "$pid" 2>/dev/null; then
    cat "$output/launch.log" >&2
    echo 'PutiaCNC exited before showing a window' >&2
    exit 1
  fi
  if xdotool search --onlyvisible --name 'PutiaCNC' > /dev/null 2>&1; then
    import -window root "$output/launch.png"
    exit 0
  fi
  sleep 1
done
cat "$output/launch.log" >&2
echo 'PutiaCNC did not show a window within 60 seconds' >&2
exit 1
