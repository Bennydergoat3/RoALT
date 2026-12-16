#!/usr/bin/env bash
set -u

out="$1"
mkdir -p "$out"
work="$(mktemp -d)"
version=$(curl -fsSL https://clientsettingscdn.roblox.com/v2/client-version/MacPlayer | sed -nE 's/.*"clientVersionUpload":"([^"]+)".*/\1/p')
curl -fsSL "https://setup.rbxcdn.com/mac/arm64/$version-RobloxPlayer.zip" -o "$work/roblox.zip"
mkdir -p "$HOME/Applications"
ditto -xk "$work/roblox.zip" "$work/unpacked"
ls "$work/unpacked"
mv "$work/unpacked"/RobloxPlayer.app "$HOME/Applications/Roblox.app" 2>/dev/null || mv "$work/unpacked"/*.app "$HOME/Applications/Roblox.app"
app="$HOME/Applications/Roblox.app"
player="$app/Contents/MacOS/RobloxPlayer"
echo "=== $version"
sw_vers
codesign --verify --strict "$app" && codesign -dv "$app" 2>&1 | grep -E 'Identifier|Team'
ls "$app/Contents/MacOS"
for key in CFBundleIdentifier CFBundleShortVersionString CFBundleVersion CFBundleExecutable LSMultipleInstancesProhibited; do
  echo "$key: $(/usr/libexec/PlistBuddy -c "Print :$key" "$app/Contents/Info.plist" 2>&1)"
done

link() {
  echo "roblox-player:1+launchmode:play+gameinfo:none+launchtime:$(date +%s)000+placelauncherurl:https%3A%2F%2Fwww.roblox.com%2FGame%2FPlaceLauncher.ashx%3Frequest%3DRequestGame%26browserTrackerId%3D$1%26placeId%3D1818+browsertrackerid:$1+robloxLocale:en_us+gameLocale:en_us+channel:"
}

state() {
  ps -axo pid,ppid,rss,comm | grep -i roblox | grep -v grep
  osascript -e 'tell application "System Events" to get {name, unix id, (count of windows)} of (every process whose name contains "Roblox")' 2>&1 | head -n 3
}

logs() {
  for file in "$1"/Library/Logs/Roblox/*; do
    [ -f "$file" ] || continue
    echo "--- $file $(stat -f %z "$file")"
    grep -nE 'BTID|BTId|rowser|ingleton|nother instance|channel|crash|ERROR' "$file" | cut -c1-240 | head -n 25
  done
}

free_semaphore() {
  python3 -c "import ctypes; print('semaphore removed:', ctypes.CDLL(None).sem_unlink(b'/RobloxPlayerUniq') == 0)"
}

round() {
  name="$1"
  first="$2"
  second="$3"
  echo "=== $name"
  mkdir -p "$first/Library/Logs" "$second/Library/Logs"
  HOME="$first" "$player" -protocolString "$(link 111000111)" >"$out/$name-1.txt" 2>&1 &
  one=$!
  sleep 25
  echo "first alone: $(kill -0 $one 2>/dev/null && echo running || echo gone)"
  state
  [ "${4:-}" = free ] && free_semaphore
  HOME="$second" "$player" -protocolString "$(link 222000222)" >"$out/$name-2.txt" 2>&1 &
  two=$!
  sleep 40
  echo "first: $(kill -0 $one 2>/dev/null && echo running || echo gone), second: $(kill -0 $two 2>/dev/null && echo running || echo gone)"
  state
  screencapture -x "$out/$name.png"
  kill $one $two 2>/dev/null
  sleep 3
  pkill -9 -i roblox
  logs "$first"
  [ "$first" = "$second" ] || logs "$second"
  for home in "$first" "$second"; do
    (cd "$home/Library" && find . -iname '*roblox*' -maxdepth 3 2>/dev/null | head -n 30)
  done
  head -n 15 "$out/$name-1.txt" "$out/$name-2.txt"
}

round shared "$HOME" "$HOME"
round shared-freed "$HOME" "$HOME" free
round separate-freed "$work/home-c" "$work/home-d" free
round separate "$work/home-a" "$work/home-b"
cp "$HOME"/Library/Logs/Roblox/*_Player_*_last.log "$out/"
cp "$HOME"/Library/Roblox/GlobalBasicSettings_13.xml "$out/" 2>/dev/null
find "$HOME/Library/Roblox" -maxdepth 2 | head -n 40
echo "=== crash reports"
ls "$HOME/Library/Logs/DiagnosticReports" 2>/dev/null
for report in "$HOME"/Library/Logs/DiagnosticReports/Roblox*.ips; do
  [ -f "$report" ] && grep -m 3 -E '"termination"|"exception"|"asi"' "$report" | cut -c1-400
done
exit 0
