#!/usr/bin/env bash
# Starts the built app on a virtual screen and fails when its window stays
# blank. Unit tests cannot see that: a wrong content security policy, for
# example, stops the interface from loading and leaves only a white window.
#
# Needs xvfb, xdotool and imagemagick (Linux).
# Usage: scripts/smoke-test.sh target/debug/lumora-convert-app [picture.png]
set -euo pipefail

app=$(realpath "$1")
picture=${2:-$(mktemp --suffix .png)}

if [ -z "${SMOKE_TEST_SCREEN:-}" ]; then
  exec env SMOKE_TEST_SCREEN=1 xvfb-run -a -s "-screen 0 1080x740x24" "$0" "$app" "$picture"
fi

home=$(mktemp -d)
HOME=$home XDG_DATA_HOME=$home LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 "$app" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; rm -rf "$home" 2>/dev/null || true' EXIT

colours=0
for _ in $(seq 30); do
  sleep 1
  kill -0 "$pid" 2>/dev/null || { echo "the app stopped by itself" >&2; exit 1; }
  xdotool search --onlyvisible --name '^Lumora Convert$' >/dev/null 2>&1 || continue
  import -window root "$picture"
  colours=$(identify -format %k "$picture")
  # The window draws text, shadows and coloured threads: hundreds of colours.
  if [ "$colours" -gt 100 ]; then
    echo "The window shows the interface ($colours colours)."
    exit 0
  fi
done
echo "the window stayed blank ($colours colours), see $picture" >&2
exit 1
