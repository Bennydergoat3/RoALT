#!/usr/bin/env bash
set -u

app=org.vinegarhq.Sober
out="${1:-sober-probe}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
scope=--user
flatpak info --user "$app" >/dev/null 2>&1 || scope=--system
user_flatpak="${FLATPAK_USER_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/flatpak}"
isolate=(pasta --config-net --quiet --)
remap=(unshare --user "--map-user=$(id -u)" "--map-group=$(id -g)" --)
x11=(--socket=x11 --nosocket=wayland --env=SDL_VIDEODRIVER=x11)

hide_secrets() {
  sed -E 's/(gameinfo:|_\|WARNING)[^+" ]*/\1<hidden>/g; s/(ROBLOSECURITY[^A-Za-z0-9]*)[^; "]*/\1<hidden>/g'
}

try() {
  echo "--- $1"
  shift
  timeout 30 "$@" 2>&1 | hide_secrets | head -n 20
  echo "exit ${PIPESTATUS[0]}"
}

clients() {
  for dir in /proc/[0-9]*; do
    comm=$(cat "$dir/comm" 2>/dev/null) || continue
    exe=$(readlink "$dir/exe" 2>/dev/null)
    case "$comm $exe" in
      *[Ss]ober* | Main\ * | pasta* | bwrap*)
        echo "pid ${dir#/proc/} parent $(awk '{print $4}' "$dir/stat" 2>/dev/null) comm '$comm' exe '$exe' rss $(awk '/VmRSS/{print $2}' "$dir/status" 2>/dev/null) home $(tr '\0' '\n' <"$dir/environ" 2>/dev/null | grep ^HOME=)"
        ;;
    esac
  done
}

windows() {
  command -v xwininfo >/dev/null || return 0
  xwininfo -root -tree | grep -E '^ +0x' | head -n 30
  for id in $(xprop -root _NET_CLIENT_LIST 2>/dev/null | grep -oE '0x[0-9a-f]+'); do
    xprop -id "$id" _NET_WM_PID WM_CLASS _NET_WM_NAME
  done
}

files() {
  (cd "$1" && find .var/app/$app -maxdepth 6 -not -path '*/cache/*' -printf '%y %s %p\n' 2>/dev/null | head -n 120)
}

echo "=== versions"
uname -r
grep PRETTY_NAME /etc/os-release
flatpak --version
flatpak info "$scope" "$app" | grep -E 'Version|Runtime|Commit'
pasta --version 2>&1 | head -n 1
cat /proc/sys/kernel/apparmor_restrict_unprivileged_userns 2>/dev/null

echo "=== isolation"
try "own network" "${isolate[@]}" id -u
try "own network, same user id" "${isolate[@]}" "${remap[@]}" id -u
try "flatpak inside" "${isolate[@]}" "${remap[@]}" flatpak run "$scope" --command=sh "$app" -c 'id -u; getent hosts roblox.com; echo "$HOME $XDG_DATA_HOME"'
try "flatpak inside, no remap" "${isolate[@]}" flatpak run "$scope" --command=sh "$app" -c 'id -u; getent hosts roblox.com; echo "$HOME $XDG_DATA_HOME"'

echo "=== first client"
flatpak run "$scope" "${x11[@]}" "$app" >"$out/first.txt" 2>&1 &
sleep "${WAIT:-40}"
clients
ss -ltnp 2>/dev/null | grep 54448
windows
files "$HOME"
command -v import >/dev/null && import -window root "$out/first.png"

echo "=== second client, own home and network"
second="$out/second-home"
mkdir -p "$second"
HOME="$second" FLATPAK_USER_DIR="$user_flatpak" XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}" XDG_DATA_HOME= XDG_CONFIG_HOME= XDG_CACHE_HOME= \
  "${isolate[@]}" "${remap[@]}" flatpak run "$scope" "${x11[@]}" "$app" >"$out/second.txt" 2>&1 &
sleep "${WAIT:-40}"
clients
windows
files "$second"
command -v import >/dev/null && import -window root "$out/second.png"

echo "=== output"
for f in first second; do
  echo "--- $f"
  hide_secrets <"$out/$f.txt" | head -n 80
done
for home in "$HOME" "$second"; do
  find "$home/.var/app/$app" -name '*.log' -size +0 2>/dev/null | while read -r file; do
    echo "--- $file"
    hide_secrets <"$file" | head -n 40
  done
done
flatpak kill "$app"
sleep 3
clients
