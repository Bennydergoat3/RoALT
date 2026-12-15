//! macOS anti-AFK + stay-awake implementation via IOKit Power Management + Quartz `CGEvent`.

use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2_core_foundation::CFString;
use objc2_core_graphics::{
    CGEvent, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
};
use tauri::{AppHandle, Manager};

use super::{BETWEEN, IDLE_MS, Plan, RESTORED, RETRY, TICK, awake_wanted, plan};
use crate::App;
use crate::commands::{instances_changed, now_ms};
use crate::instances::{process, window};

const K_VK_F13: u16 = 105;
const K_IOPM_ASSERTION_LEVEL_ON: u32 = 255;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: &CFString,
        assertion_level: u32,
        assertion_name: &CFString,
        assertion_id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(assertion_id: u32) -> i32;
}

static AWAKE_ASSERTION: Mutex<Option<u32>> = Mutex::new(None);
static IDLE_STATE: Mutex<IdleState> = Mutex::new(IdleState { last_ours: None, last_user: None });

struct IdleState {
    last_ours: Option<Instant>,
    last_user: Option<Instant>,
}

fn keep_awake(on: bool) {
    let mut slot = AWAKE_ASSERTION.lock().unwrap_or_else(|e| e.into_inner());
    match (on, *slot) {
        (true, None) => {
            let kind = CFString::from_static_str("PreventUserIdleSystemSleep");
            let name = CFString::from_static_str("RoALT supervising active Roblox clients");
            let mut id: u32 = 0;
            // SAFETY: valid CFStrings and local out pointer for IOKit power assertion.
            let rc = unsafe { IOPMAssertionCreateWithName(&kind, K_IOPM_ASSERTION_LEVEL_ON, &name, &raw mut id) };
            if rc == 0 {
                *slot = Some(id);
            } else {
                log::debug!("anti-AFK: IOPMAssertionCreateWithName failed ({rc})");
            }
        }
        (false, Some(id)) => {
            // SAFETY: releases the assertion ID created above.
            let _ = unsafe { IOPMAssertionRelease(id) };
            *slot = None;
        }
        _ => {}
    }
}

fn idle_ms() -> u32 {
    let secs = CGEventSource::seconds_since_last_event_type(
        CGEventSourceStateID::CombinedSessionState,
        CGEventType(u32::MAX),
    );
    if !secs.is_finite() || secs <= 0.0 {
        return 0;
    }
    let ms = (secs * 1000.0).round();
    if ms >= f64::from(u32::MAX) { u32::MAX } else { ms as u32 }
}

pub(crate) fn note_user() {
    let ms = idle_ms();
    let now = Instant::now();
    let mut st = IDLE_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let from_ours = st.last_ours.is_some_and(|t| {
        let ours_ms = t.elapsed().as_millis() as i64;
        (i64::from(ms) - ours_ms).abs() < 300
    });
    if !from_ours {
        st.last_user = now.checked_sub(Duration::from_millis(u64::from(ms))).or(Some(now));
    }
}

pub(crate) fn mark_ours() {
    IDLE_STATE.lock().unwrap_or_else(|e| e.into_inner()).last_ours = Some(Instant::now());
}

pub(crate) fn user_idle_ms() -> u32 {
    let ms = idle_ms();
    let st = IDLE_STATE.lock().unwrap_or_else(|e| e.into_inner());
    if let (Some(ours), Some(user)) = (st.last_ours, st.last_user) {
        let ours_ms = ours.elapsed().as_millis() as i64;
        if (i64::from(ms) - ours_ms).abs() < 300 {
            return u32::try_from(user.elapsed().as_millis()).unwrap_or(u32::MAX);
        }
    }
    ms
}

pub fn send_vk(keycode: u16, down: bool) {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    let Some(ev) = CGEvent::new_keyboard_event(source.as_deref(), keycode, down) else {
        log::warn!("anti-AFK: could not create CGEvent for keycode {keycode}");
        return;
    };
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
}

enum Pressed {
    Yes,
    No,
    Interrupted,
}

fn press_pid(pid: u32) -> Pressed {
    if !crate::platform::accessibility_granted() {
        return Pressed::No;
    }
    let prev = process::foreground_pid();
    let sent = window::activate_pid(pid);
    let mut user = false;
    if sent {
        send_vk(K_VK_F13, true);
        sleep(Duration::from_millis(40));
        if idle_ms() < 20 {
            user = true;
        }
        send_vk(K_VK_F13, false);
        sleep(Duration::from_millis(40));
        mark_ours();
    }
    if let Some(prev_pid) = prev
        && prev_pid != pid
        && process::foreground_pid() != Some(prev_pid)
        && !window::activate_pid(prev_pid)
    {
        log::warn!("anti-AFK: couldn't give the focus back to the previous app; stopping this round");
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
        let Some((wid, minimized)) = process::main_window(c.pid) else {
            log::debug!("anti-AFK: instance {} has no window", c.id);
            continue;
        };
        if minimized {
            window::unhide(c.pid, wid);
            sleep(RESTORED);
        }
        let r = press_pid(c.pid);
        if minimized {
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
                log::info!("anti-AFK: instance {} couldn't be brought to the front (check Accessibility permission)", c.id);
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
