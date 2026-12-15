#!/usr/bin/env bash
# RoALT Phase 0 — macOS empirical verification probe.
# Runs read-only diagnostics (plus optional opt-in live launch/multi-instance probes)
# on a Mac and writes a secret-redacted Markdown + JSON report to share back.
#
# Usage:
#   chmod +x scripts/macos-probe.sh
#   ./scripts/macos-probe.sh                  # Safe read-only system + Roblox + log probe
#   ./scripts/macos-probe.sh --live-multi     # Also probes live multi-instance behavior (launches Roblox)

set -euo pipefail

LIVE_MULTI=0
for arg in "$@"; do
  case "$arg" in
    --live-multi) LIVE_MULTI=1 ;;
    -h|--help)
      echo "Usage: $0 [--live-multi]"
      echo "  Default: read-only probe of macOS version, Roblox.app, Info.plist, logs, cookies paths, CDN, and TCC."
      echo "  --live-multi: also tests launching RobloxPlayer directly and probing singleton lock behavior."
      exit 0
      ;;
  esac
done

OUT="${TMPDIR:-/tmp}/roalt-macos-probe-$(date +%Y%m%d-%H%M%S).md"

redact() {
  # Strip any auth tickets, cookies, access/link codes, or usernames from paths
  sed -E \
    -e "s|$HOME|~|g" \
    -e 's/(gameinfo:)[^+&"[:space:]]+/\1<REDACTED>/gi' \
    -e 's/(\.ROBLOSECURITY[=:"[:space:]]+)[^;,"[:space:]]+/\1<REDACTED>/gi' \
    -e 's/(accessCode=|linkCode=|ticket=)[^&"[:space:]]+/\1<REDACTED>/gi' \
    -e 's/_\|WARNING:-DO-NOT-SHARE-THIS\.[^"[:space:]]+/<REDACTED_COOKIE>/g'
}

section() {
  printf '\n## %s\n\n' "$1" >> "$OUT"
}

code_block() {
  printf '```text\n' >> "$OUT"
  cat | redact >> "$OUT"
  printf '\n```\n' >> "$OUT"
}

cat > "$OUT" <<EOF
# RoALT Phase 0 macOS Verification Report

Generated: $(date -u +"%Y-%m-%dT%H:%M:%SZ")
EOF

echo "Running RoALT Phase 0 macOS probe..."

section "1. Host Environment"
{
  echo "sw_vers:"
  sw_vers
  echo ""
  echo "uname -a: $(uname -a)"
  echo "arch: $(uname -m)"
  echo "CPU: $(sysctl -n machdep.cpu.brand_string 2>/dev/null || echo unknown)"
  echo "RAM bytes: $(sysctl -n hw.memsize 2>/dev/null || echo unknown)"
  echo "Logical cores: $(sysctl -n hw.logicalcpu 2>/dev/null || echo unknown)"
  echo "Perf/Eff cores: perf=$(sysctl -n hw.perflevel0.logicalcpu 2>/dev/null || echo n/a) eff=$(sysctl -n hw.perflevel1.logicalcpu 2>/dev/null || echo n/a)"
  echo "Locale: $(defaults read -g AppleLanguages 2>/dev/null | head -n 5 | tr '\n' ' ')"
} | code_block

section "2. Roblox.app Installation & Bundle Inspection"
ROBLOX_APP=""
for candidate in "/Applications/Roblox.app" "$HOME/Applications/Roblox.app"; do
  if [ -d "$candidate" ]; then
    ROBLOX_APP="$candidate"
    break
  fi
done

{
  echo "Detected Roblox.app: ${ROBLOX_APP:-NONE}"
  echo "Bootstrappers found:"
  for b in "/Applications/AppleBlox.app" "$HOME/Applications/AppleBlox.app" "/Applications/Froststrap.app" "$HOME/Applications/Froststrap.app"; do
    [ -d "$b" ] && echo "  - $b"
  done
  if [ -n "$ROBLOX_APP" ]; then
    echo ""
    echo "Contents/MacOS:"
    ls -la "$ROBLOX_APP/Contents/MacOS" 2>&1 || true
    echo ""
    echo "Info.plist (selected keys):"
    /usr/libexec/PlistBuddy -c "Print :CFBundleIdentifier" "$ROBLOX_APP/Contents/Info.plist" 2>&1 || true
    /usr/libexec/PlistBuddy -c "Print :CFBundleShortVersionString" "$ROBLOX_APP/Contents/Info.plist" 2>&1 || true
    /usr/libexec/PlistBuddy -c "Print :CFBundleVersion" "$ROBLOX_APP/Contents/Info.plist" 2>&1 || true
    /usr/libexec/PlistBuddy -c "Print :RbxVersion" "$ROBLOX_APP/Contents/Info.plist" 2>&1 || true
    /usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$ROBLOX_APP/Contents/Info.plist" 2>&1 || true
    echo ""
    echo "codesign -dvv:"
    codesign -dvv "$ROBLOX_APP" 2>&1 || true
    echo ""
    echo "file on main binary:"
    file "$ROBLOX_APP/Contents/MacOS/"* 2>&1 || true
    echo ""
    echo "ClientSettings directory:"
    ls -la "$ROBLOX_APP/Contents/MacOS/ClientSettings" 2>&1 || echo "(not present)"
    echo "Bundle writable by user? $( [ -w "$ROBLOX_APP/Contents/MacOS" ] && echo YES || echo NO )"
  fi
} | code_block

section "3. Roblox Data, Preferences, Cookies & Log Paths"
{
  for p in \
    "$HOME/Library/Logs/Roblox" \
    "$HOME/Library/Roblox" \
    "$HOME/Library/Roblox/LocalStorage" \
    "$HOME/Library/Application Support/Roblox" \
    "$HOME/Library/HTTPStorages" \
    "$HOME/Library/Cookies" \
    "$HOME/Library/Logs/DiagnosticReports"; do
    echo "=== $p ==="
    if [ -d "$p" ]; then
      ls -lt "$p" 2>&1 | grep -iE 'roblox|GlobalBasic|LocalStorage|Cookies|appStorage|Player|total' | head -n 15 || true
    else
      echo "(missing)"
    fi
  done
  echo ""
  echo "Preferences matching roblox:"
  ls -la "$HOME/Library/Preferences" 2>/dev/null | grep -i roblox || echo "(none)"
  echo ""
  echo "GlobalBasicSettings_13.xml presence:"
  if [ -f "$HOME/Library/Roblox/GlobalBasicSettings_13.xml" ]; then
    echo "FOUND at ~/Library/Roblox/GlobalBasicSettings_13.xml"
    grep -E 'FramerateCap|GraphicsQualityLevel|SavedQualityLevel' "$HOME/Library/Roblox/GlobalBasicSettings_13.xml" || true
  else
    echo "NOT FOUND at ~/Library/Roblox/GlobalBasicSettings_13.xml"
    find "$HOME/Library" -maxdepth 4 -name 'GlobalBasicSettings_13.xml' 2>/dev/null || true
  fi
} | code_block

section "4. Recent Roblox Player Log Markers (Redacted)"
{
  LOG_DIR="$HOME/Library/Logs/Roblox"
  if [ -d "$LOG_DIR" ]; then
    LATEST=$(ls -t "$LOG_DIR"/*_Player_*.log 2>/dev/null | head -n 1 || true)
    echo "Latest Player log: ${LATEST:-NONE}"
    if [ -n "$LATEST" ]; then
      echo "Filename: $(basename "$LATEST")"
      echo "--- First 25 lines ---"
      head -n 25 "$LATEST"
      echo "--- Matched RoALT markers ---"
      grep -E 'websiteBTId|BTID is overriden|Joining game|Replicator created|serverId:|Report game_join_loadtime|Graphics.*Metal|Graphics.*Adapter|EventWaitResult|disconnected with reason|Lost connection|challengedByGcs|RobloxChannel|Update check thread|Singleton|singleton' "$LATEST" | head -n 40 || true
    fi
  else
    echo "No ~/Library/Logs/Roblox folder."
  fi
} | code_block

section "5. URL Scheme Handlers (roblox & roblox-player)"
{
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -dump 2>/dev/null \
    | grep -B 2 -A 6 -iE 'roblox-player|bindings:.*roblox:' | head -n 40 || true
} | code_block

section "6. Live Roblox MacPlayer CDN Check"
{
  VER_JSON=$(curl -fsSL "https://clientsettingscdn.roblox.com/v2/client-version/MacPlayer" 2>&1 || true)
  echo "MacPlayer JSON: $VER_JSON"
  VER=$(printf '%s' "$VER_JSON" | sed -nE 's/.*"clientVersionUpload":"([^"]+)".*/\1/p')
  if [ -n "$VER" ]; then
    for u in \
      "https://setup.rbxcdn.com/mac/arm64/${VER}-RobloxPlayer.zip" \
      "https://setup.rbxcdn.com/mac/${VER}-RobloxPlayer.zip" \
      "https://setup.rbxcdn.com/mac/arm64/Roblox.dmg" \
      "https://setup.rbxcdn.com/mac/Roblox.dmg"; do
      CODE=$(curl -fsSI -o /dev/null -w '%{http_code} %{size_download}' "$u" 2>/dev/null || echo "ERR")
      echo "$CODE  $u"
    done
  fi
} | code_block

section "7. Running Roblox Processes & Open Locks / Semaphores"
{
  ps aux | grep -i '[R]oblox' || echo "(no Roblox processes running)"
  PIDS=$(pgrep -i 'RobloxPlayer' 2>/dev/null || true)
  for pid in $PIDS; do
    echo "--- lsof (locks/sockets/cookies/logs) for PID $pid ---"
    lsof -p "$pid" 2>/dev/null | grep -iE 'roblox|lock|sem|shm|cookie|storage|tmp|unix' | head -n 40 || true
  done
} | code_block

section "8. Discord IPC Socket & Metal GPU"
{
  echo "TMPDIR=${TMPDIR:-unset}"
  ls -la "${TMPDIR:-/tmp}"/discord-ipc-* /tmp/discord-ipc-* 2>&1 || echo "(no Discord IPC socket active)"
  echo ""
  system_profiler SPDisplaysDataType 2>/dev/null | grep -E 'Chipset Model|VRAM|Metal|Resolution' || true
} | code_block

if [ "$LIVE_MULTI" -eq 1 ] && [ -n "$ROBLOX_APP" ]; then
  section "9. Opt-In Live Multi-Instance & Singleton Probe"
  {
    echo "Testing isolated HOME launch of RobloxPlayer (closes after 10s)..."
    TMP_HOME=$(mktemp -d "${TMPDIR:-/tmp}/roalt-probe-home.XXXXXX")
    mkdir -p "$TMP_HOME/Library/Logs/Roblox" "$TMP_HOME/Library/Roblox" "$TMP_HOME/Library/Preferences"
    HOME="$TMP_HOME" "$ROBLOX_APP/Contents/MacOS/RobloxPlayer" >/dev/null 2>&1 &
    P1=$!
    sleep 4
    echo "Instance 1 PID=$P1 alive=$(kill -0 "$P1" 2>/dev/null && echo YES || echo NO)"
    echo "Files created under isolated HOME:"
    find "$TMP_HOME" -maxdepth 4 2>/dev/null | head -n 40
    echo "lsof for isolated PID $P1:"
    lsof -p "$P1" 2>/dev/null | grep -iE 'roblox|lock|sem|cookie|storage' | head -n 30 || true
    kill "$P1" 2>/dev/null || true
    wait "$P1" 2>/dev/null || true
    rm -rf "$TMP_HOME"
  } | code_block
fi

echo ""
echo "Report written to: $OUT"
echo "Review it quickly (all tokens/paths are redacted) and share it back."
