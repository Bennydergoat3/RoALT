#!/usr/bin/env bash
set -u

app=org.vinegarhq.Sober
out="${1:-sober-probe}"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
scope=--user
flatpak info --user "$app" >/dev/null 2>&1 || scope=--system
user_flatpak="${FLATPAK_USER_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/flatpak}"
ports=(-t none -u none -T none -U none)
resolver=/run/systemd/resolve/io.systemd.Resolve
wait_for_network='n=0; until [ "$(wc -l </proc/net/route)" -gt 1 ] || [ $n -ge 100 ]; do n=$((n+1)); sleep 0.1; done'
instances="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/.flatpak"
x11=(--socket=x11 --nosocket=wayland --env=SDL_VIDEODRIVER=x11)

hide_secrets() {
  sed -E 's/(gameinfo:|_\|WARNING)[^+" ]*/\1<hidden>/g; s/(ROBLOSECURITY[^A-Za-z0-9]*)[^; "]*/\1<hidden>/g'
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

sandbox_of() {
  for _ in $(seq 1 50); do
    for dir in "$instances"/*/; do
      [ "$(cat "$dir/pid" 2>/dev/null)" = "$1" ] || continue
      child=$(grep -oE '"child-pid": *[0-9]+' "$dir/bwrapinfo.json" 2>/dev/null | grep -oE '[0-9]+$')
      [ -n "$child" ] && echo "$child" && return 0
    done
    sleep 0.1
  done
  echo "no instance for $1 in $instances" >&2
  return 1
}

attach() {
  child=$(sandbox_of "$1") || return 1
  echo "sandbox pid $child user $(readlink "/proc/$child/ns/user") net $(readlink "/proc/$child/ns/net"), host net $(readlink /proc/self/ns/net)"
  pasta --config-net "${ports[@]}" -f "$child" >"$out/pasta-$1.txt" 2>&1 &
  echo "pasta $!"
}

own_network() {
  echo "--- $1"
  shift
  flatpak run "$scope" --unshare=network "$@" --command=sh "$app" -c "$wait_for_network"'; echo "waited $n"; id -u; cat /etc/resolv.conf | grep -v "^#"; grep hosts /etc/nsswitch.conf; cat /proc/net/route; ls -l /run/systemd/resolve 2>&1; getent ahostsv4 www.roblox.com; curl -sS -m 10 -o /dev/null -w "https %{http_code}\n" https://www.roblox.com/ 2>&1; echo "$HOME $XDG_DATA_HOME"' >"$out/net.txt" 2>&1 &
  run=$!
  attach "$run"
  wait "$run"
  cat "$out/net.txt"
  sleep 2
  cat "$out/pasta-$run.txt"
  pgrep -a pasta || echo "pasta ended by itself"
  pkill pasta
}

infos() {
  for dir in "$instances"/*/; do
    echo "--- $dir pid $(cat "$dir/pid" 2>/dev/null)"
    grep -E '^(name|instance-path|app-path|session-bus-proxy)=' "$dir/info"
    cat "$dir/bwrapinfo.json"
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

echo "=== own network, attached from outside"
own_network "plain"
own_network "with the resolver socket" "--filesystem=$resolver"
for rule in /etc/apparmor.d/*pasta* /etc/apparmor.d/*passt*; do ls -l "$rule"; done
sudo -n dmesg 2>/dev/null | grep -i 'apparmor="DENIED"' | tail -n 20

echo "=== first client"
flatpak run "$scope" "${x11[@]}" "$app" >"$out/first.txt" 2>&1 &
sleep "${WAIT:-40}"
clients
infos
ss -ltnp 2>/dev/null | grep 54448
windows
files "$HOME"
command -v import >/dev/null && import -window root "$out/first.png"

echo "=== second client, own home and network"
second="$out/second-home"
mkdir -p "$second"
HOME="$second" FLATPAK_USER_DIR="$user_flatpak" XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}" XDG_DATA_HOME= XDG_CONFIG_HOME= XDG_CACHE_HOME= \
  flatpak run "$scope" --unshare=network "--filesystem=$resolver" "${x11[@]}" --command=sh "$app" -c "$wait_for_network"'; exec sober "$@"' sober >"$out/second.txt" 2>&1 &
attach $!
sleep "${WAIT:-40}"
clients
infos
windows
files "$second"
cat "$out"/pasta-*.txt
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
pgrep -a pasta
