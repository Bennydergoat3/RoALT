//! Linux Anti-AFK & stay-awake implementation.
//!
//! Input priority:
//! 1. Cordial `devctl.sock` (direct key tap, no focus steal, works on X11 + Wayland!)
//! 2. Hyprland `sendshortcut` (`F13` directly to target PID, no focus steal)
//! 3. X11 `x11rb` XTest (`KEY_PRESS`/`KEY_RELEASE` on X11 keycode 191 = F13)

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use x11rb::connection::Connection;
use x11rb::protocol::{screensaver, xtest};
use x11rb::rust_connection::RustConnection;

use super::{BETWEEN, IDLE_MS, Plan, RESTORED, RETRY, TICK, awake_wanted, plan};
use crate::App;
use crate::commands::{instances_changed, now_ms};
use crate::instances::{process, window};

/// X11 evdev keycode for F13 (evdev 183 + 8 = 191).
const X11_KEY_F13: u8 = 191;
const X11_KEY_PRESS: u8 = 2;
const X11_KEY_RELEASE: u8 = 3;

static INHIBIT_COOKIE: Mutex<Option<u32>> = Mutex::new(None);
static LAST_USER_MS: AtomicU64 = AtomicU64::new(0);
static LAST_OURS_MS: AtomicU64 = AtomicU64::new(0);

fn monotonic_ms() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn keep_awake(want: bool) {
    let mut guard = INHIBIT_COOKIE.lock().unwrap_or_else(|e| e.into_inner());
    let has = guard.is_some();
    if want == has {
        return;
    }
    if want {
        let cookie = std::thread::spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
            rt.block_on(async {
                let conn = zbus::Connection::session().await.ok()?;
                let reply = conn
                    .call_method(
                        Some("org.freedesktop.ScreenSaver"),
                        "/org/freedesktop/ScreenSaver",
                        Some("org.freedesktop.ScreenSaver"),
                        "Inhibit",
                        &("RoALT", "Keeping Linux awake while Roblox runs"),
                    )
                    .await
                    .ok()?;
                reply.body().deserialize::<u32>().ok()
            })
        })
        .join()
        .ok()
        .flatten();
        *guard = cookie;
    } else if let Some(cookie) = guard.take() {
        let _ = std::thread::spawn(move || {
            let Some(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build().ok() else {
                return;
            };
            rt.block_on(async {
                if let Ok(conn) = zbus::Connection::session().await {
                    let _ = conn
                        .call_method(
                            Some("org.freedesktop.ScreenSaver"),
                            "/org/freedesktop/ScreenSaver",
                            Some("org.freedesktop.ScreenSaver"),
                            "UnInhibit",
                            &(cookie,),
                        )
                        .await;
                }
            });
        });
    }
}

fn x11_idle_ms() -> Option<u32> {
    let (conn, screen_num) = RustConnection::connect(None).ok()?;
    let root = conn.setup().roots[screen_num].root;
    let reply = screensaver::query_info(&conn, root).ok()?.reply().ok()?;
    Some(reply.ms_since_user_input)
}

fn idle_ms() -> u32 {
    x11_idle_ms().unwrap_or(u32::MAX)
}

pub(crate) fn note_user() {
    let raw = idle_ms();
    let now = monotonic_ms();
    if raw < u32::MAX {
        let ev = now.saturating_sub(u64::from(raw));
        let ours = LAST_OURS_MS.load(Ordering::Relaxed);
        if ev > ours.saturating_add(150) {
            LAST_USER_MS.store(ev, Ordering::Relaxed);
        }
    }
}

pub(crate) fn mark_ours() {
    LAST_OURS_MS.store(monotonic_ms(), Ordering::Relaxed);
}

pub(crate) fn user_idle_ms() -> u32 {
    note_user();
    let last = LAST_USER_MS.load(Ordering::Relaxed);
    if last == 0 {
        return idle_ms();
    }
    monotonic_ms().saturating_sub(last).min(u64::from(u32::MAX)) as u32
}

pub fn send_vk(keycode: u16, down: bool) {
    let Ok((conn, screen_num)) = RustConnection::connect(None) else { return };
    let root = conn.setup().roots[screen_num].root;
    let ev_type = if down { X11_KEY_PRESS } else { X11_KEY_RELEASE };
    let _ = xtest::fake_input(&conn, ev_type, keycode as u8, 0, root, 0, 0, 0);
    let _ = conn.flush();
}

fn devctl_tap_f13(pid: u32) -> bool {
    let Some(sock) = crate::launcher::client::devctl_socket_for_pid(pid) else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect(&sock) else { return false };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    writeln!(stream, "key F13").is_ok()
}

fn hypr_tap_f13(pid: u32) -> bool {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none_or(|v| v.is_empty()) {
        return false;
    }
    Command::new("hyprctl")
        .args(["dispatch", "sendshortcut", &format!(",F13,pid:{pid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

enum Pressed {
    Yes,
    No,
    Interrupted,
}

fn press_pid(pid: u32) -> Pressed {
    if devctl_tap_f13(pid) {
        mark_ours();
        return Pressed::Yes;
    }
    if hypr_tap_f13(pid) {
        mark_ours();
        return Pressed::Yes;
    }
    let prev = process::foreground_pid();
    let sent = window::activate_pid(pid);
    let mut user = false;
    if sent {
        send_vk(u16::from(X11_KEY_F13), true);
        sleep(Duration::from_millis(40));
        if idle_ms() < 20 {
            user = true;
        }
        send_vk(u16::from(X11_KEY_F13), false);
        sleep(Duration::from_millis(40));
        mark_ours();
    }
    if let Some(prev_pid) = prev
        && prev_pid != pid
        && process::foreground_pid() != Some(prev_pid)
        && !window::activate_pid(prev_pid)
    {
        log::warn!("anti-AFK: couldn't give focus back to previous window; stopping this round");
        return Pressed::Interrupted;
    }
    match (sent, user) {
        (_, true) => Pressed::Interrupted,
        (true, false) => Pressed::Yes,
        (false, false) => Pressed::No,
    }
}

pub fn tick(app: &AppHandle) -> Duration {
    let s = app.state::<App>();
    let v = match s.db.settings() {
        Ok(v) => v,
        Err(e) => {
            log::warn!("anti-AFK: could not read settings: {e}");
            return TICK;
        }
    };
    let clients = if v.anti_afk.enabled { s.tracker.afk_clients() } else { Vec::new() };
    keep_awake(awake_wanted(&v, s.tracker.any_live(), !clients.is_empty()));
    if clients.is_empty() || crate::session::locked() {
        return TICK;
    }
    if super::super::remote_input::holding() {
        return Duration::from_millis(u64::from(IDLE_MS));
    }
    let clients: Vec<_> = clients.into_iter().filter(|c| !process::hung(c.pid)).collect();
    let idle = idle_ms();
    let ids = match plan(&clients, now_ms(), v.anti_afk.interval_min, idle) {
        Plan::Wait => return TICK,
        Plan::Busy => return Duration::from_millis(u64::from(IDLE_MS.saturating_sub(idle))),
        Plan::Press(ids) => ids,
    };
    note_user();
    let mut failed = false;
    for c in clients.iter().filter(|c| ids.contains(&c.id)) {
        if user_idle_ms() < IDLE_MS {
            failed = true;
            break;
        }
        // Cordial `devctl.sock` works even without a visible X11 window.
        let win = process::main_window(c.pid);
        let minimized = win.is_some_and(|(_, m)| m);
        if let Some((wid, true)) = win
            && crate::launcher::client::devctl_socket_for_pid(c.pid).is_none()
        {
            window::unhide(c.pid, wid);
            sleep(RESTORED);
        }
        let r = press_pid(c.pid);
        if let Some((wid, true)) = win
            && crate::launcher::client::devctl_socket_for_pid(c.pid).is_none()
        {
            window::hide(wid);
        }
        match r {
            Pressed::Yes => {
                log::info!("anti-AFK: pressed F13 in instance {} (minimized: {minimized})", c.id);
                s.tracker.mark_afk(&c.id, now_ms());
                crate::activity::afk_pressed(app, &c.id, true);
            }
            Pressed::No => {
                failed = true;
                log::info!("anti-AFK: instance {} could not be nudged on this compositor", c.id);
                crate::activity::afk_pressed(app, &c.id, false);
            }
            Pressed::Interrupted => {
                failed = true;
                break;
            }
        }
        sleep(BETWEEN);
    }
    instances_changed(app);
    if failed { RETRY } else { TICK }
}
