use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager};
#[cfg(windows)]
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
#[cfg(windows)]
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSActive, WTSFreeMemory, WTSINFOEX_LEVEL1_W, WTSINFOEXW,
    WTSQuerySessionInformationW, WTSRegisterSessionNotification, WTSSessionInfoEx,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetSystemMetrics, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, RegisterClassW, SM_REMOTESESSION,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_CONNECT,
    WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
#[cfg(windows)]
use windows::core::{PWSTR, w};

use crate::App;
use crate::model::VaultMode;

static LOCKED: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();
static SUSPENDED_AT: AtomicI64 = AtomicI64::new(0);
static CLIENTS_AT_SUSPEND: AtomicUsize = AtomicUsize::new(0);

pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

#[cfg(windows)]
pub fn remote() -> bool {
    // SAFETY: reads one system metric.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

#[cfg(not(windows))]
pub fn remote() -> bool {
    false
}

#[cfg(windows)]
pub fn spawn(app: AppHandle) {
    let _ = APP.set(app);
    let started = std::thread::Builder::new().name("session".into()).spawn(|| {
        if let Err(e) = run() {
            log::warn!("Windows locking and sleep not followed: {e}");
        }
    });
    if let Err(e) = started {
        log::warn!("Windows locking and sleep not followed: {e}");
    }
}

#[cfg(target_os = "macos")]
pub fn spawn(app: AppHandle) {
    use std::ptr::NonNull;
    use block2::RcBlock;
    use objc2_app_kit::{NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceWillSleepNotification};
    use objc2_foundation::{NSDistributedNotificationCenter, NSNotification, NSString};

    let _ = APP.set(app.clone());
    let _ = app.run_on_main_thread(|| {
        let dist = NSDistributedNotificationCenter::defaultCenter();
        let ws = NSWorkspace::sharedWorkspace().notificationCenter();

        let lock_block = RcBlock::new(|_: NonNull<NSNotification>| {
            on_lock();
        });
        let unlock_block = RcBlock::new(|_: NonNull<NSNotification>| {
            on_unlock();
        });
        let sleep_block = RcBlock::new(|_: NonNull<NSNotification>| {
            went_away(true);
        });
        let wake_block = RcBlock::new(|_: NonNull<NSNotification>| {
            woke();
        });

        let lock_name = NSString::from_str("com.apple.screenIsLocked");
        let unlock_name = NSString::from_str("com.apple.screenIsUnlocked");
        // SAFETY: observers live for the process lifetime via `std::mem::forget`; blocks are thread-safe.
        unsafe {
            std::mem::forget(dist.addObserverForName_object_queue_usingBlock(
                Some(&lock_name),
                None,
                None,
                &lock_block,
            ));
            std::mem::forget(dist.addObserverForName_object_queue_usingBlock(
                Some(&unlock_name),
                None,
                None,
                &unlock_block,
            ));
            std::mem::forget(ws.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceWillSleepNotification),
                None,
                None,
                &sleep_block,
            ));
            std::mem::forget(ws.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidWakeNotification),
                None,
                None,
                &wake_block,
            ));
        }
    });
}

#[cfg(target_os = "linux")]
pub fn spawn(app: AppHandle) {
    let _ = APP.set(app);
    tauri::async_runtime::spawn(async {
        use futures_util::StreamExt;
        use zbus::{Connection, MatchRule, MessageStream, message::Type};

        // System bus: logind PrepareForSleep & Session Lock/Unlock.
        let sys_task = tauri::async_runtime::spawn(async {
            let Ok(conn) = Connection::system().await else { return };
            let Ok(sleep_rule) = MatchRule::builder()
                .msg_type(Type::Signal)
                .interface("org.freedesktop.login1.Manager")
                .and_then(|b| b.member("PrepareForSleep"))
                .map(|b| b.build())
            else {
                return;
            };
            let Ok(mut sleep_stream) = MessageStream::for_match_rule(sleep_rule, &conn, None).await else { return };
            while let Some(Ok(msg)) = sleep_stream.next().await {
                if let Ok(going_to_sleep) = msg.body().deserialize::<bool>() {
                    if going_to_sleep {
                        went_away(true);
                    } else {
                        woke();
                    }
                }
            }
        });

        let sess_task = tauri::async_runtime::spawn(async {
            let Ok(conn) = Connection::session().await else { return };
            let Ok(rule) = MatchRule::builder()
                .msg_type(Type::Signal)
                .member("ActiveChanged")
                .map(|b| b.build())
            else {
                return;
            };
            let Ok(mut stream) = MessageStream::for_match_rule(rule, &conn, None).await else { return };
            while let Some(Ok(msg)) = stream.next().await {
                // KDE signals on org.freedesktop.ScreenSaver, GNOME and others on an interface of their own.
                let from_screensaver = msg.header().interface().is_some_and(|i| i.as_str().ends_with(".ScreenSaver"));
                if from_screensaver && let Ok(active) = msg.body().deserialize::<bool>() {
                    if active {
                        on_lock();
                    } else {
                        on_unlock();
                    }
                }
            }
        });

        let _ = tokio::join!(sys_task, sess_task);
    });
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub fn spawn(app: AppHandle) {
    let _ = APP.set(app);
}

fn on_lock() {
    LOCKED.store(true, Ordering::Relaxed);
    crate::instances::remote_input::release_all();
    went_away(false);
    crate::activity::went_away(crate::commands::now_ms());
    if let Some(app) = APP.get() {
        app.state::<App>().remote.notify_lock_state_changed();
    }
}

fn on_unlock() {
    LOCKED.store(false, Ordering::Relaxed);
    if let Some(app) = APP.get() {
        app.state::<App>().remote.notify_lock_state_changed();
        if crate::main_shown() {
            crate::activity::came_back(app, crate::commands::now_ms());
        }
    }
}

#[cfg(windows)]
fn run() -> windows::core::Result<()> {
    // A message-only window gets no power broadcasts, so this one is hidden.
    // SAFETY: a hidden window of this thread, kept for the app's lifetime; the loop is its pump.
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(on_message), lpszClassName: w!("roalt-session"), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("roalt-session"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None)?;
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)?;
        LOCKED.store(locked_now(), Ordering::Relaxed);
        log::info!("session: remote {}, locked {}, connected {}", remote(), locked(), connected_now());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn session_now<T>(read: impl FnOnce(&WTSINFOEX_LEVEL1_W) -> T) -> Option<T> {
    let mut buf = PWSTR::null();
    let mut len = 0;
    // SAFETY: Windows allocates `buf` (a WTSINFOEXW) for this call; it's read, then freed.
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut len).is_err() || buf.is_null() {
            return None;
        }
        let info = &*(buf.0 as *const WTSINFOEXW);
        let value = (info.Level == 1).then(|| read(&info.Data.WTSInfoExLevel1));
        WTSFreeMemory(buf.0 as _);
        value
    }
}

#[cfg(windows)]
fn locked_now() -> bool {
    session_now(|i| i.SessionFlags == WTS_SESSIONSTATE_LOCK as i32).unwrap_or(false)
}

#[cfg(windows)]
fn connected_now() -> bool {
    session_now(|i| i.SessionState == WTSActive).unwrap_or(false)
}

#[cfg(windows)]
unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let what = w.0 as u32;
    match msg {
        WM_WTSSESSION_CHANGE => log::info!(
            "session event {} for session {}: RoALT locked {}, Windows locked {}, connected {}, remote {}",
            event_name(what),
            l.0,
            locked(),
            locked_now(),
            connected_now(),
            remote()
        ),
        WM_DISPLAYCHANGE => log::info!("display changed to {}x{}", l.0 & 0xffff, (l.0 >> 16) & 0xffff),
        _ => {}
    }
    match msg {
        WM_WTSSESSION_CHANGE if what == WTS_SESSION_LOCK && !locked() => on_lock(),
        WM_WTSSESSION_CHANGE if what == WTS_SESSION_UNLOCK && locked() => on_unlock(),
        WM_WTSSESSION_CHANGE if disconnected(what) && !locked() && !connected_now() => {
            log::info!("Windows session disconnected (Remote Desktop or a console switch)");
            on_lock();
        }
        WM_WTSSESSION_CHANGE if connected(what) && locked() && !locked_now() => {
            log::info!("Windows session connected again");
            on_unlock();
        }
        WM_POWERBROADCAST if what == PBT_APMSUSPEND => went_away(true),
        WM_POWERBROADCAST if what == PBT_APMRESUMEAUTOMATIC => woke(),
        _ => {}
    }
    // SAFETY: the default for every message (TRUE for a power broadcast).
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

#[cfg(windows)]
fn event_name(what: u32) -> String {
    match what {
        1 => "console connect".into(),
        2 => "console disconnect".into(),
        3 => "remote connect".into(),
        4 => "remote disconnect".into(),
        5 => "logon".into(),
        6 => "logoff".into(),
        7 => "lock".into(),
        8 => "unlock".into(),
        9 => "remote control".into(),
        other => format!("code {other}"),
    }
}

#[cfg(windows)]
fn disconnected(what: u32) -> bool {
    what == WTS_REMOTE_DISCONNECT || what == WTS_CONSOLE_DISCONNECT
}

#[cfg(windows)]
fn connected(what: u32) -> bool {
    what == WTS_REMOTE_CONNECT || what == WTS_CONSOLE_CONNECT
}

fn should_lock(mode: VaultMode, setting: bool, already: bool, held_open: bool) -> bool {
    mode == VaultMode::Master && setting && !already && !held_open
}

fn went_away(asleep: bool) {
    let Some(app) = APP.get() else { return };
    let s = app.state::<App>();
    if asleep {
        crate::instances::rejoin::sleeping();
        SUSPENDED_AT.store(crate::commands::now_ms(), Ordering::Relaxed);
        CLIENTS_AT_SUSPEND.store(s.tracker.clients().len(), Ordering::Relaxed);
    }
    let v = s.db.settings().unwrap_or_else(|e| {
        log::warn!("Windows {}: settings unreadable, using the defaults: {e}", if asleep { "sleeps" } else { "locked" });
        crate::model::Settings::default()
    });
    if should_lock(s.vault.mode(), v.lock_on_session_lock, s.vault.is_locked(), crate::vault_held_open(app)) {
        log::info!("vault locked: Windows {}", if asleep { "goes to sleep" } else { "was locked" });
        crate::commands::lock_vault_now(app);
    }
    if !asleep && v.anti_afk.enabled && !s.tracker.afk_clients().is_empty() {
        crate::activity::record(app, None, None, crate::model::ActivityKind::AfkBlocked, None);
        crate::discord::afk_blocked(app);
    }
}

fn slept_min(suspended_at: i64, now: i64) -> Option<u32> {
    let min = (now - suspended_at) / 60_000;
    (suspended_at > 0 && min >= 1).then(|| u32::try_from(min).unwrap_or(u32::MAX))
}

fn woke() {
    let Some(app) = APP.get() else { return };
    let slept = slept_min(SUSPENDED_AT.swap(0, Ordering::Relaxed), crate::commands::now_ms());
    let clients = CLIENTS_AT_SUSPEND.swap(0, Ordering::Relaxed);
    log::info!("Windows woke after {} min of sleep with {clients} clients running: relaunches try again", slept.unwrap_or_default());
    crate::instances::rejoin::woke();
    if let Some(min) = slept {
        crate::activity::record(app, None, None, crate::model::ActivityKind::Woke, Some(&format!("{min} min")));
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        crate::instances::rejoin::retry_now();
        tokio::time::sleep(Duration::from_secs(30)).await;
        if let Some(slept_min) = slept.filter(|_| clients > 0) {
            let relaunching = app.state::<App>().tracker.list().iter().filter(|i| i.relaunching).count();
            crate::discord::notify(app, crate::discord::Event::Woke { slept_min, clients, relaunching });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unneeded_master_vault_locks() {
        assert!(should_lock(VaultMode::Master, true, false, false));
        assert!(!should_lock(VaultMode::Dpapi, true, false, false), "DPAPI has nothing to lock");
        assert!(!should_lock(VaultMode::Master, false, false, false), "turned off");
        assert!(!should_lock(VaultMode::Master, true, true, false), "already locked");
        assert!(!should_lock(VaultMode::Master, true, false, true), "running clients need it");
    }

    #[test]
    fn counts_whole_minutes_slept() {
        assert_eq!(slept_min(0, 1_000_000_000), None, "never went to sleep");
        assert_eq!(slept_min(1_000_000, 1_059_999), None, "under a minute");
        assert_eq!(slept_min(1_000_000, 1_000_000 + 5 * 3_600_000), Some(300));
    }
}
