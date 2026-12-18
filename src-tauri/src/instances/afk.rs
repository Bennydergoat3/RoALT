// Roblox kicks a client after 20 minutes without input (reason 278). Keys posted to its window
// (WM_KEYDOWN, with or without WM_ACTIVATE) and focus alone don't count; a real SendInput key does
// (measured 2026-11-02).

#[cfg(windows)]
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::sleep;
use std::time::Duration;
#[cfg(windows)]
use std::time::Instant;

use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;
#[cfg(windows)]
use windows::Win32::Foundation::HWND;
#[cfg(windows)]
use windows::Win32::System::SystemInformation::GetTickCount;
#[cfg(windows)]
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, LASTINPUTINFO, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow};

#[cfg(windows)]
use super::{process, window};
#[cfg(windows)]
use crate::App;
#[cfg(windows)]
use crate::commands::{instances_changed, now_ms};
use crate::model::Settings;

#[cfg(target_os = "macos")]
#[path = "afk_mac.rs"]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) use mac::{mark_ours, note_user, user_idle_ms};
#[cfg(target_os = "macos")]
pub(super) use mac::{send_vk, tick};

#[cfg(target_os = "linux")]
#[path = "afk_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::{mark_ours, note_user, user_idle_ms};
#[cfg(target_os = "linux")]
pub(super) use linux::tick;

const IDLE_MS: u32 = 5_000;
const TICK: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(30);
#[cfg(windows)]
const SETTLE: Duration = Duration::from_millis(500);
const BETWEEN: Duration = Duration::from_millis(100);
#[cfg(windows)]
const F13: u16 = 0x64;
const RESTORED: Duration = Duration::from_millis(300);

#[derive(Clone, Debug, PartialEq)]
pub struct AfkClient {
    pub id: String,
    pub pid: u32,
    pub since: i64,
}

#[derive(Debug, PartialEq)]
pub enum Plan {
    Wait,
    Busy,
    Press(Vec<String>),
}

pub fn due_at(since: i64, interval_min: u32) -> i64 {
    let every = i64::from(interval_min) * 60_000;
    since + every - since.rem_euclid(every / 5 + 1)
}

pub fn plan(clients: &[AfkClient], now: i64, interval_min: u32, idle_ms: u32) -> Plan {
    let due: Vec<String> = clients.iter().filter(|c| now >= due_at(c.since, interval_min)).map(|c| c.id.clone()).collect();
    if due.is_empty() {
        Plan::Wait
    } else if idle_ms < IDLE_MS {
        Plan::Busy
    } else {
        Plan::Press(due)
    }
}

pub fn awake_wanted(v: &Settings, running: bool, afk_clients: bool) -> bool {
    afk_clients || (v.stay_awake && running && v.relaunches_on())
}

pub fn spawn(app: AppHandle) {
    let started = std::thread::Builder::new().name("anti-afk".into()).spawn(move || {
        loop {
            sleep(tick(&app));
        }
    });
    if let Err(e) = started {
        log::warn!("anti-AFK not running: {e}");
    }
}

#[cfg(windows)]
fn tick(app: &AppHandle) -> Duration {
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
    // Windows brings no window to the front while the session is locked.
    if clients.is_empty() || crate::session::locked() {
        return TICK;
    }
    if super::remote_input::holding() {
        return Duration::from_millis(u64::from(IDLE_MS));
    }
    let clients: Vec<_> = clients.into_iter().filter(|c| !process::hung(c.pid)).collect();
    let idle = idle_ms();
    let ids = match plan(&clients, now_ms(), v.anti_afk.interval_min, idle) {
        Plan::Wait => return TICK,
        Plan::Busy => return Duration::from_millis(u64::from(IDLE_MS.saturating_sub(idle))),
        Plan::Press(ids) => ids,
    };
    let mut failed = false;
    // Our own SendInput moves GetLastInputInfo too.
    let mut ours = last_input();
    if let Some(t) = ours && t != OURS.load(Ordering::Relaxed) {
        USER_AT.store(t, Ordering::Relaxed);
    }
    for c in clients.iter().filter(|c| ids.contains(&c.id)) {
        if last_input() != ours {
            failed = true;
            break;
        }
        let Some((hwnd, minimized)) = process::main_window(c.pid) else {
            log::debug!("anti-AFK: instance {} has no window", c.id);
            continue;
        };
        if minimized {
            window::unhide(c.pid, hwnd);
            sleep(RESTORED);
        }
        let before = last_input();
        let r = press(hwnd);
        if minimized {
            window::hide(hwnd);
        }
        ours = last_input();
        match r {
            Pressed::Yes => {
                log::info!(
                    "anti-AFK: pressed F13 in instance {} (minimized: {minimized}, Windows saw the input: {}, remote session: {})",
                    c.id,
                    ours != before,
                    crate::session::remote()
                );
                s.tracker.mark_afk(&c.id, now_ms());
                crate::activity::afk_pressed(app, &c.id, true);
            }
            Pressed::No => {
                failed = true;
                log::info!("anti-AFK: instance {} couldn't be brought to the front", c.id);
                crate::activity::afk_pressed(app, &c.id, false);
            }
            Pressed::Interrupted => {
                failed = true;
                break;
            }
        }
        sleep(BETWEEN);
    }
    if let Some(t) = ours {
        OURS.store(t, Ordering::Relaxed);
    }
    instances_changed(app);
    if failed { RETRY } else { TICK }
}

// SetThreadExecutionState is per thread: this one, for the app's lifetime.
#[cfg(windows)]
fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    // SAFETY: only sets this thread's execution state.
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

#[cfg(windows)]
fn last_input() -> Option<u32> {
    let mut li = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `li` is a local with cbSize set, as GetLastInputInfo requires.
    unsafe { GetLastInputInfo(&mut li) }.as_bool().then_some(li.dwTime)
}

#[cfg(windows)]
pub(crate) fn idle_ms() -> u32 {
    let Some(t) = last_input() else {
        log::warn!("anti-AFK: GetLastInputInfo failed: {}", std::io::Error::last_os_error());
        return 0;
    };
    // SAFETY: no arguments; the tick count wraps the same way dwTime does.
    unsafe { GetTickCount() }.wrapping_sub(t)
}

#[cfg(windows)]
static OURS: AtomicU32 = AtomicU32::new(0);
#[cfg(windows)]
static USER_AT: AtomicU32 = AtomicU32::new(0);

#[cfg(windows)]
pub(crate) fn note_user() {
    if let Some(t) = last_input()
        && t != OURS.load(Ordering::Relaxed)
    {
        USER_AT.store(t, Ordering::Relaxed);
    }
}

#[cfg(windows)]
pub(crate) fn mark_ours() {
    if let Some(t) = last_input() {
        OURS.store(t, Ordering::Relaxed);
    }
}

#[cfg(windows)]
pub(crate) fn user_idle_ms() -> u32 {
    if last_input() == Some(OURS.load(Ordering::Relaxed)) {
        // SAFETY: no arguments; the tick count wraps the same way dwTime does.
        unsafe { GetTickCount() }.wrapping_sub(USER_AT.load(Ordering::Relaxed))
    } else {
        idle_ms()
    }
}

#[cfg(windows)]
enum Pressed {
    Yes,
    No,
    Interrupted,
}

#[cfg(windows)]
fn press(hwnd: HWND) -> Pressed {
    // SAFETY: reads which window is in front.
    let prev = unsafe { GetForegroundWindow() };
    // SAFETY: reads which window is in front.
    let sent = to_front(hwnd) && unsafe { GetForegroundWindow() } == hwnd;
    let mut user = false;
    if sent {
        key(VIRTUAL_KEY(0), F13, KEYEVENTF_SCANCODE);
        let after_down = last_input();
        sleep(Duration::from_millis(40));
        user = last_input() != after_down;
        key(VIRTUAL_KEY(0), F13, KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP);
        sleep(Duration::from_millis(40));
    }
    // SAFETY: reads which window is in front.
    if !prev.is_invalid() && prev != hwnd && unsafe { GetForegroundWindow() } != prev && !to_front(prev) {
        log::warn!("anti-AFK: couldn't give the focus back to the previous window; stopping this round");
        return Pressed::Interrupted;
    }
    match (sent, user) {
        (_, true) => Pressed::Interrupted,
        (true, false) => Pressed::Yes,
        (false, false) => Pressed::No,
    }
}

// A SetForegroundWindow that worked leaves no window in front until the window's own thread takes
// the focus (0.1 to 15 ms with Roblox clients, measured 2026-11-15).
#[cfg(windows)]
fn in_front(hwnd: HWND) -> bool {
    let until = Instant::now() + SETTLE;
    loop {
        // SAFETY: reads which window is in front.
        let now = unsafe { GetForegroundWindow() };
        if !now.is_invalid() || Instant::now() >= until {
            return now == hwnd;
        }
        sleep(Duration::from_millis(1));
    }
}

// A zero-movement mouse input makes this process the last input source, which lifts Windows'
// foreground lock without any window reacting (an ALT tap would open menus).
#[cfg(windows)]
pub(super) fn to_front(hwnd: HWND) -> bool {
    // SAFETY: a window-manager call on a top-level window handle; one that is gone just fails.
    if unsafe { SetForegroundWindow(hwnd) }.as_bool() && in_front(hwnd) {
        return true;
    }
    // SAFETY: attaches this thread's input to the foreground thread only for these calls; both thread ids are live.
    unsafe {
        let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        if fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool() {
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
    if in_front(hwnd) {
        return true;
    }
    if crate::session::locked() {
        return false;
    }
    let nudge = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
    };
    // SAFETY: one fully initialised mouse INPUT and its size, as SendInput requires.
    if unsafe { SendInput(&[nudge], size_of::<INPUT>() as i32) } == 0 {
        log::debug!("anti-AFK: mouse nudge not sent: {}", std::io::Error::last_os_error());
    }
    // SAFETY: as the first SetForegroundWindow.
    let _ = unsafe { SetForegroundWindow(hwnd) };
    in_front(hwnd)
}

#[cfg(windows)]
pub(super) fn key(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    };
    // SAFETY: one fully initialised keyboard INPUT and its size, as SendInput requires.
    if unsafe { SendInput(&[input], size_of::<INPUT>() as i32) } == 0 {
        log::warn!("anti-AFK: SendInput sent no key: {}", std::io::Error::last_os_error());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(id: &str, since: i64) -> AfkClient {
        AfkClient { id: id.into(), pid: 1, since }
    }

    #[test]
    fn stays_awake_only_for_supervised_clients() {
        let off = Settings { stay_awake: false, auto_rejoin: true, ..Settings::default() };
        let rejoin = Settings { auto_rejoin: true, ..Settings::default() };
        let timed = Settings { restart_every_h: 6, ..Settings::default() };
        assert!(awake_wanted(&off, false, true), "anti-AFK clients keep it awake whatever stayAwake says");
        assert!(awake_wanted(&rejoin, true, false));
        assert!(awake_wanted(&timed, true, false));
        assert!(!awake_wanted(&Settings::default(), true, false), "nothing looks after them");
        assert!(!awake_wanted(&rejoin, false, false), "no clients");
        assert!(!awake_wanted(&off, true, false), "stayAwake off");
    }

    #[test]
    fn presses_up_to_a_fifth_early_and_never_late() {
        let every = 15 * 60_000;
        let dues: Vec<i64> = (0..500).map(|i| 1_700_000_000_000 + i * 7_919).map(|since| due_at(since, 15) - since).collect();
        assert!(dues.iter().all(|&d| (every - every / 5..=every).contains(&d)));
        assert!(dues.iter().any(|&d| d < every - every / 10), "the interval varies");
    }

    #[test]
    fn presses_only_due_clients_while_the_user_is_away() {
        let min = 60_000;
        let clients = [client("a", 0), client("b", 10 * min), client("c", 15 * min + 1)];
        let ids = |v: &[&str]| Plan::Press(v.iter().map(|s| s.to_string()).collect());
        assert_eq!(plan(&clients, 15 * min - 1, 15, 60_000), Plan::Wait);
        assert_eq!(plan(&[], 99 * min, 15, 60_000), Plan::Wait);
        assert_eq!(plan(&clients, 15 * min, 15, 60_000), ids(&["a"]));
        assert_eq!(plan(&clients, 25 * min, 15, 5_000), ids(&["a", "b"]));
        assert_eq!(plan(&clients, 25 * min, 15, 4_999), Plan::Busy);
        assert_eq!(plan(&clients, 25 * min, 15, 0), Plan::Busy);
        assert_eq!(plan(&clients, 5 * min, 15, 0), Plan::Wait);
        assert_eq!(plan(&clients, 31 * min, 1, 10_000), ids(&["a", "b", "c"]));
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn fronts_real_clients() {
        let clients: Vec<HWND> =
            process::roblox_processes().iter().filter_map(|p| process::main_window(p.pid)).filter(|&(_, minimized)| !minimized).map(|(w, _)| w).collect();
        assert!(!clients.is_empty(), "needs a Roblox client that isn't minimized");
        while idle_ms() < IDLE_MS {
            sleep(Duration::from_millis(250));
        }
        // SAFETY: reads which window is in front.
        let prev = unsafe { GetForegroundWindow() };
        assert!(!prev.is_invalid(), "needs a window in front to go back to");
        let mut failed = 0;
        for &w in clients.iter().cycle().take(clients.len() * 5) {
            failed += usize::from(!to_front(w)) + usize::from(!to_front(prev));
        }
        assert_eq!(failed, 0, "times a window didn't come to the front, of {}", clients.len() * 10);
    }
}
