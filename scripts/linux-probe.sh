#!/usr/bin/env bash
# RoALT Linux QA environment probe — collects non-sensitive host diagnostics for bug reports.
set -u

echo "=== RoALT Linux Environment Probe ==="
date -u
echo "Kernel: $(uname -srmo)"
if [ -r /etc/os-release ]; then
  grep -E '^(PRETTY_NAME|ID|VERSION_ID)=' /etc/os-release || true
fi
if command -v ldd >/dev/null 2>&1; then
  echo "glibc: $(ldd --version 2>/dev/null | head -n 1)"
fi

echo ""
echo "=== Display & Compositor ==="
echo "XDG_SESSION_TYPE=${XDG_SESSION_TYPE:-<unset>}"
echo "XDG_CURRENT_DESKTOP=${XDG_CURRENT_DESKTOP:-<unset>}"
echo "WAYLAND_DISPLAY=${WAYLAND_DISPLAY:-<unset>}"
echo "DISPLAY=${DISPLAY:-<unset>}"
echo "HYPRLAND_INSTANCE_SIGNATURE=${HYPRLAND_INSTANCE_SIGNATURE:+<set>}"
echo "SWAYSOCK=${SWAYSOCK:+<set>}"
for tool in hyprctl swaymsg xdg-mime pactl zenity kdialog flatpak; do
  if command -v "$tool" >/dev/null 2>&1; then
    echo "tool $tool: $(command -v "$tool")"
  else
    echo "tool $tool: MISSING"
  fi
done

echo ""
echo "=== GPU & WebKitGTK ==="
if [ -r /proc/driver/nvidia/version ]; then
  head -n 1 /proc/driver/nvidia/version
fi
ls -la /dev/dri 2>/dev/null || echo "/dev/dri unreadable"
if command -v pkg-config >/dev/null 2>&1; then
  echo "webkit2gtk-4.1: $(pkg-config --modversion webkit2gtk-4.1 2>/dev/null || echo 'no dev pkg')"
fi
ldconfig -p 2>/dev/null | grep -E 'libwebkit2gtk-4\.1|libayatana-appindicator3|libappindicator3' | head -n 6 || true

echo ""
echo "=== Secret Service (Keyring) ==="
if command -v busctl >/dev/null 2>&1; then
  busctl --user list 2>/dev/null | grep -iE 'secrets|keyring|kwallet|oo7' || echo "No Secret Service name seen on session D-Bus"
else
  echo "busctl unavailable"
fi

echo ""
echo "=== Roblox Runtimes (Cordial / Sober) ==="
for bin in cordial-run cordial sober; do
  if command -v "$bin" >/dev/null 2>&1; then
    echo "bin $bin: $(command -v "$bin")"
  fi
done
if command -v flatpak >/dev/null 2>&1; then
  for id in io.github.luohoa97.Cordial org.vinegarhq.Sober; do
    if flatpak info "$id" >/dev/null 2>&1; then
      echo "flatpak $id: INSTALLED ($(flatpak info --show-version "$id" 2>/dev/null || echo unknown))"
    else
      echo "flatpak $id: not installed"
    fi
  done
fi
echo "xdg-mime roblox-player: $(xdg-mime query default x-scheme-handler/roblox-player 2>/dev/null || echo '<none>')"
echo "Running Roblox-like processes:"
ps -eo pid,comm,args 2>/dev/null | grep -iE 'cordial|sober|roblox' | grep -v grep | head -n 15 || true
