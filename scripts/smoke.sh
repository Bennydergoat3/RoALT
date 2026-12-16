#!/usr/bin/env bash
set -euo pipefail

out="$1"
shift
mkdir -p "$out"
export ROALT_DATA_DIR
ROALT_DATA_DIR="$(mktemp -d)"
log="$ROALT_DATA_DIR/logs/roalt.log"

"$@" >"$out/stdout.txt" 2>&1 &
pid=$!

shown=0
for second in $(seq 1 30); do
  sleep 1
  if grep -q "main window shown" "$log" 2>/dev/null; then
    shown=1
    echo "main window shown after ${second}s"
    break
  fi
  kill -0 "$pid" 2>/dev/null || break
done

if [ "$shown" = 1 ]; then
  sleep 3
  if command -v screencapture >/dev/null; then
    screencapture -x "$out/screen.png" || echo "no screenshot"
  elif command -v import >/dev/null; then
    import -window root "$out/screen.png" || echo "no screenshot"
  fi
fi

alive=0
quit=1
if kill -0 "$pid" 2>/dev/null; then
  alive=1
  if command -v osascript >/dev/null; then
    osascript -e 'tell application "System Events" to tell application process "RoALT" to keystroke "q" using command down' &
    for _ in $(seq 1 15); do
      kill -0 "$pid" 2>/dev/null || break
      sleep 1
    done
    grep -q "shutting down" "$log" || quit=0
  fi
  kill "$pid" 2>/dev/null || true
fi
cp "$log" "$out/roalt.log" 2>/dev/null || true

if [ "$shown" != 1 ] || [ "$alive" != 1 ]; then
  echo "::error::smoke failed: window shown=$shown, still running=$alive"
  tail -n 60 "$out/stdout.txt" "$out/roalt.log" 2>/dev/null || true
  exit 1
fi
if [ "$quit" != 1 ]; then
  echo "::warning::quitting from the menu didn't shut RoALT down cleanly"
fi
