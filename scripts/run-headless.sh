#!/usr/bin/env bash
# Run NOVA Explorer under Xvfb and capture a screenshot for verification.
# Usage: scripts/run-headless.sh [output.png]
set -euo pipefail

source /home/user/.local/gpui-env.sh
export DISPLAY="${DISPLAY:-:99}"
OUT="${1:-/home/user/nova-explorer/docs/screenshot.png}"

# Start a virtual X server if none is running.
if ! pgrep -f "Xvfb ${DISPLAY}" >/dev/null 2>&1; then
  Xvfb "${DISPLAY}" -screen 0 1600x1000x24 >/tmp/xvfb.log 2>&1 &
  sleep 1.5
fi

BIN=/home/user/nova-explorer/target/debug/nova-explorer
[ -x "$BIN" ] || { echo "binary not found: $BIN (run cargo build first)"; exit 1; }

"$BIN" >/tmp/nova-explorer.log 2>&1 &
APP_PID=$!

# Give the GPU renderer time to come up and paint a few frames.
sleep 8

if ! kill -0 "$APP_PID" 2>/dev/null; then
  echo "APP CRASHED — log tail:"
  tail -40 /tmp/nova-explorer.log
  exit 1
fi

mkdir -p "$(dirname "$OUT")"
if command -v scrot >/dev/null 2>&1; then
  scrot -o "$OUT"
elif command -v import >/dev/null 2>&1; then
  import -window root "$OUT"
else
  echo "no screenshot tool available"
fi

echo "screenshot: $OUT"
echo "--- app log tail ---"
tail -20 /tmp/nova-explorer.log

kill "$APP_PID" 2>/dev/null || true
wait "$APP_PID" 2>/dev/null || true
echo "app stopped cleanly"
