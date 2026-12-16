#[cfg(windows)]
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::sync::{LazyLock, MutexGuard};
use std::time::{Duration, Instant};

#[cfg(windows)]
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
#[cfg(windows)]
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowTextW, HWND_TOP, IsIconic, IsZoomed, LWA_ALPHA,
    SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, SW_SHOWMINNOACTIVE,
    SMTO_ABORTIFHUNG, SW_SHOWNOACTIVATE, SendMessageTimeoutW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT,
    WM_SETTEXT, WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_EX_LAYERED, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME,
};

#[cfg(windows)]
use super::afk;
use super::process;
#[cfg(windows)]
use crate::error::{AppError, Result};

#[cfg(target_os = "macos")]
#[path = "window_mac.rs"]
mod mac;
#[cfg(target_os = "macos")]
pub(crate) use mac::{mac_main_window, window_bounds};
#[cfg(target_os = "macos")]
pub(super) use mac::{activate_pid, hide};
#[cfg(target_os = "macos")]
pub use mac::{default_frame, frame_of, micro, place, recover, retitle, retitled, show, sweep, tile, unhide};

#[cfg(target_os = "linux")]
#[path = "window_linux.rs"]
mod linux;
#[cfg(target_os = "linux")]
pub(crate) use linux::{can_enumerate, linux_foreground_pid, linux_main_window, pid_for_wid, window_bounds};
#[cfg(target_os = "linux")]
pub(super) use linux::{activate_pid, hide};
#[cfg(target_os = "linux")]
pub use linux::{default_frame, frame_of, micro, place, recover, retitle, retitled, show, sweep, tile, unhide};

pub struct Thumb {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    Focus,
    Minimize,
    Restore,
}

#[derive(Clone)]
pub struct Shot {
    pub thumb: Arc<Thumb>,
    pub seq: u32,
    pub at: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Live = 0,
    Minimized = 1,
    NoWindow = 2,
    Pending = 3,
    Unsupported = 4,
}

pub fn status_of(minimized: Option<bool>, has_shot: bool, unsupported: bool) -> Status {
    match (minimized, has_shot, unsupported) {
        (None, ..) => Status::NoWindow,
        (Some(true), ..) => Status::Minimized,
        (Some(false), true, _) => Status::Live,
        (Some(false), false, true) => Status::Unsupported,
        (Some(false), false, false) => Status::Pending,
    }
}

pub struct Preview {
    pub status: Status,
    pub hidden: bool,
    pub shot: Option<Shot>,
}

impl Preview {
    pub fn to_bytes(&self, known: u32) -> Vec<u8> {
        let (w, h, seq, age) = self.shot.as_ref().map_or((0, 0, 0, 0), |s| {
            (s.thumb.width, s.thumb.height, s.seq, u32::try_from(s.at.elapsed().as_millis()).unwrap_or(u32::MAX))
        });
        let rgba = self.shot.as_ref().filter(|s| s.seq != known).map_or(&[][..], |s| &s.thumb.rgba);
        let mut b = Vec::with_capacity(24 + rgba.len());
        for v in [w, h, self.status as u32, u32::from(self.hidden), seq, age] {
            b.extend(v.to_le_bytes());
        }
        b.extend_from_slice(rgba);
        b
    }
}

pub fn preview(pid: Option<u32>, max_w: Option<u32>, remote: bool) -> Preview {
    let Some((hwnd, iconic)) = pid.and_then(process::main_window) else {
        return Preview { status: status_of(None, false, false), hidden: false, shot: None };
    };
    if !iconic && let Some(max_w) = max_w {
        super::capture::request(hwnd, max_w, remote);
    }
    let shot = super::capture::last(hwnd, max_w, remote);
    Preview { status: status_of(Some(iconic), shot.is_some(), super::capture::unsupported(hwnd, remote)), hidden: iconic, shot }
}

#[cfg(windows)]
const GHOST: u32 = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
#[cfg(windows)]
const OLD_PARK_LEFT: i32 = -15_000;
#[cfg(windows)]
const OLD_PARK_BACK: (i32, i32) = (100, 100);
const RESTORE_TRIES: u32 = 3;
const RESTORE_GAP: Duration = Duration::from_millis(30);
const RESTORE_WAITS: u32 = 66;
#[cfg(windows)]
const MOST_FIXING: usize = 4;
const SHOW_ALL_WAIT: Duration = Duration::from_secs(3);

// Restoring from minimized grows a client to Roblox's minimum.
#[cfg(windows)]
static TINY: Mutex<Vec<TinyClient>> = Mutex::new(Vec::new());

#[cfg(windows)]
struct TinyClient {
    pid: u32,
    size: (u32, u32),
}

#[cfg(windows)]
static TINY_TRIED: LazyLock<Mutex<HashMap<u32, Instant>>> = LazyLock::new(Mutex::default);
#[cfg(windows)]
const TINY_RETRY: Duration = Duration::from_secs(60);
#[cfg(windows)]
static TINY_FIXING: Mutex<Vec<isize>> = Mutex::new(Vec::new());
#[cfg(windows)]
static RESIZING: Mutex<Vec<isize>> = Mutex::new(Vec::new());
const RESIZE_WAITS: u32 = 100;
const RESIZE_GAP: Duration = Duration::from_millis(20);
pub(super) const UNHIDE_TIME: Duration =
    RESTORE_GAP.saturating_mul(RESTORE_TRIES + RESTORE_WAITS).saturating_add(RESIZE_GAP.saturating_mul(RESIZE_WAITS));
#[cfg(windows)]
const MIN_CLIENT_SIZE: u32 = 16;

#[cfg(windows)]
fn sane_client_size((w, h): (u32, u32)) -> bool {
    w >= MIN_CLIENT_SIZE && h >= MIN_CLIENT_SIZE
}

#[cfg(windows)]
fn size_set_now(pid: u32) {
    TINY_TRIED.lock().unwrap_or_else(|e| e.into_inner()).insert(pid, Instant::now());
}

#[cfg(windows)]
fn tiny() -> MutexGuard<'static, Vec<TinyClient>> {
    TINY.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(windows)]
fn set_tiny(pid: u32, size: Option<(u32, u32)>) {
    size_set_now(pid);
    let mut t = tiny();
    t.retain(|e| e.pid != pid);
    if let Some(size) = size.filter(|&s| sane_client_size(s)) {
        t.push(TinyClient { pid, size });
    }
}

#[cfg(windows)]
fn has_ghost_bits(hwnd: HWND) -> bool {
    // SAFETY: reads one window's style; no message reaches the client.
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & GHOST == GHOST }
}

#[cfg(windows)]
fn opaque(hwnd: HWND) {
    // SAFETY: a window-manager call on a top-level layered window.
    if let Err(e) = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA) } {
        log::debug!("alpha not reset: {e}");
    }
}

#[cfg(windows)]
fn clear_ghost(hwnd: HWND) {
    // SAFETY: changes one top-level window's extended style.
    unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & !GHOST) as isize) };
}

#[cfg(windows)]
pub(super) fn hide(hwnd: HWND) {
    // SAFETY: a window-manager call on a top-level window; posted.
    let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE) };
}

#[cfg(windows)]
fn un_iconify(hwnd: HWND) {
    for n in 0..RESTORE_TRIES + RESTORE_WAITS {
        // SAFETY: reads one window's state, and a window-manager call on it; posted.
        unsafe {
            if !IsIconic(hwnd).as_bool() {
                return;
            }
            if n < RESTORE_TRIES {
                let _ = ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        std::thread::sleep(RESTORE_GAP);
    }
}

#[cfg(windows)]
pub fn user_sized(pid: u32, hwnd: HWND) {
    // SAFETY: reads one window's state.
    if unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() } {
        return;
    }
    if let Some(size) = client_size(hwnd).filter(|&s| sane_client_size(s))
        && let Some(e) = tiny().iter_mut().find(|e| e.pid == pid)
    {
        e.size = size;
    }
}

#[cfg(windows)]
fn back_to_tiny(pid: u32, hwnd: HWND) {
    let Some(size) = tiny().iter().find(|e| e.pid == pid).map(|e| e.size).filter(|&s| sane_client_size(s)) else { return };
    // SAFETY: reads one window's state.
    if unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() } || client_size(hwnd) == Some(size) {
        return;
    }
    size_set_now(pid);
    let (fw, fh) = frame_or_default(hwnd);
    free_resize(hwnd, (0, 0, size.0 as i32 + fw, size.1 as i32 + fh), true);
}

#[cfg(windows)]
fn keep_tiny(pid: u32, hwnd: HWND, recent: bool) {
    let Some(size) = tiny().iter().find(|e| e.pid == pid).map(|e| e.size).filter(|&s| sane_client_size(s)) else { return };
    let h = hwnd.0 as isize;
    // SAFETY: reads which window is in front and one window's state.
    if recent || client_size(hwnd) == Some(size) || unsafe { GetForegroundWindow() == hwnd || IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() } || process::hung(pid) {
        return;
    }
    {
        let mut fixing = TINY_FIXING.lock().unwrap_or_else(|e| e.into_inner());
        if fixing.contains(&h) || fixing.len() >= MOST_FIXING {
            return;
        }
        fixing.push(h);
    }
    log::info!("client {pid}: tiny but {:?}: putting it back to {size:?}", client_size(hwnd));
    std::thread::spawn(move || {
        let hwnd = HWND(h as *mut _);
        back_to_tiny(pid, hwnd);
        if !unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() }
            && let Some(now) = client_size(hwnd).filter(|&now| sane_client_size(now) && now != size)
            && let Some(e) = tiny().iter_mut().find(|e| e.pid == pid && e.size == size)
        {
            log::info!("client {pid}: stays at {now:?}, not {size:?}");
            e.size = now;
        }
        TINY_FIXING.lock().unwrap_or_else(|e| e.into_inner()).retain(|f| *f != h);
    });
}

#[cfg(windows)]
pub fn sweep(clients: &[(u32, Option<(u32, u32)>)]) {
    {
        let recent: Vec<u32> = TINY_TRIED.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, at)| at.elapsed() < TINY_RETRY).map(|(p, _)| *p).collect();
        let mut t = tiny();
        t.retain(|e| clients.iter().any(|c| c.0 == e.pid && (c.1.is_some() || recent.contains(&e.pid))));
        for &(pid, size) in clients {
            if let Some(size) = size
                && !recent.contains(&pid)
                && !t.iter().any(|e| e.pid == pid)
            {
                t.push(TinyClient { pid, size });
            }
        }
        drop(t);
        TINY_TRIED.lock().unwrap_or_else(|e| e.into_inner()).retain(|pid, _| clients.iter().any(|c| c.0 == *pid));
        for &(pid, _) in clients {
            if let Some((hwnd, false)) = process::main_window(pid) {
                keep_tiny(pid, hwnd, recent.contains(&pid));
            }
        }
    }
}

#[cfg(windows)]
static ORIGINAL: LazyLock<Mutex<HashMap<u32, Vec<u16>>>> = LazyLock::new(Mutex::default);

#[cfg(windows)]
pub fn retitled() -> bool {
    !ORIGINAL.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

#[cfg(windows)]
pub fn retitle(want: &[(u32, Option<String>)]) {
    let mut original = ORIGINAL.lock().unwrap_or_else(|e| e.into_inner());
    original.retain(|pid, _| want.iter().any(|w| w.0 == *pid));
    for (pid, title) in want {
        if (title.is_none() && !original.contains_key(pid)) || process::hung(*pid) {
            continue;
        }
        let Some((hwnd, _)) = process::main_window(*pid) else { continue };
        let mut buf = [0u16; 512];
        // SAFETY: another process's window answers from its cached text; nothing is sent to it.
        let len = unsafe { GetWindowTextW(hwnd, &mut buf) }.max(0) as usize;
        let now = &buf[..len];
        let goal: Vec<u16> = match title {
            Some(t) => t.encode_utf16().collect(),
            None => original[pid].clone(),
        };
        if now == goal.as_slice() {
            if title.is_none() {
                original.remove(pid);
            }
            continue;
        }
        if title.is_some() {
            original.entry(*pid).or_insert_with(|| now.to_vec());
        }
        let wide: Vec<u16> = goal.into_iter().chain([0]).collect();
        let sent = unsafe { SendMessageTimeoutW(hwnd, WM_SETTEXT, WPARAM(0), LPARAM(wide.as_ptr() as isize), SMTO_ABORTIFHUNG, 250, None) }.0 != 0;
        if sent && title.is_none() {
            original.remove(pid);
        }
    }
}

#[cfg(windows)]
pub fn unhide(pid: u32, hwnd: HWND) {
    // SAFETY: reads one window's state.
    if !unsafe { IsIconic(hwnd) }.as_bool() {
        return;
    }
    if process::hung(pid) {
        // SAFETY: a window-manager call on a top-level window; posted.
        let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        return;
    }
    un_iconify(hwnd);
    back_to_tiny(pid, hwnd);
    // SAFETY: a window-manager call on a top-level window; queued.
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
}

fn all_at_once<T: Send + 'static>(items: Vec<T>, limit: Duration, each: fn(T)) -> bool {
    let (done, finished) = std::sync::mpsc::channel();
    let left = items.len();
    for item in items {
        let done = done.clone();
        std::thread::spawn(move || {
            each(item);
            let _ = done.send(());
        });
    }
    let until = Instant::now() + limit;
    (0..left).all(|_| finished.recv_timeout(until.saturating_duration_since(Instant::now())).is_ok())
}

pub fn show_all(pids: &[u32], what: Show) {
    let items: Vec<(u32, Show)> = pids.iter().map(|&pid| (pid, what)).collect();
    all_at_once(items, SHOW_ALL_WAIT, |(pid, what)| {
        if let Err(e) = show(pid, what) {
            log::debug!("show all: client {pid}: {e}");
        }
    });
}

#[cfg(windows)]
pub fn recover() {
    let pids: Vec<u32> = process::roblox_processes().into_iter().map(|p| p.pid).collect();
    all_at_once(pids, Duration::ZERO, recover_one);
}

#[cfg(windows)]
fn recover_one(pid: u32) {
    let Some((hwnd, iconic)) = process::main_window(pid) else { return };
    if has_ghost_bits(hwnd) {
        log::info!("client {pid} was left hidden: showing it");
        opaque(hwnd);
        clear_ghost(hwnd);
    }
    if iconic {
        // A minimized window's rect is its icon's; where it comes back to is in its placement.
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // SAFETY: reads and sets one window's placement, through a local with length set.
        unsafe {
            if GetWindowPlacement(hwnd, &mut wp).is_ok() && wp.rcNormalPosition.left <= OLD_PARK_LEFT {
                log::info!("client {pid} would come back off-screen: moving it back");
                wp.rcNormalPosition = back_from_park(wp.rcNormalPosition);
                wp.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
                let _ = SetWindowPlacement(hwnd, &wp);
            }
        }
        return;
    }
    let mut r = RECT::default();
    // SAFETY: reads one window's rectangle into a local.
    if unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() && r.left <= OLD_PARK_LEFT {
        log::info!("client {pid} was left off-screen: moving it back");
        // SAFETY: a window-manager call on a top-level window; queued.
        let _ = unsafe { SetWindowPos(hwnd, None, OLD_PARK_BACK.0, OLD_PARK_BACK.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
}

#[cfg(windows)]
fn back_from_park(r: RECT) -> RECT {
    let (x, y) = OLD_PARK_BACK;
    RECT { left: x, top: y, right: x + r.right - r.left, bottom: y + r.bottom - r.top }
}

#[cfg(windows)]
pub fn show(pid: u32, what: Show) -> Result<()> {
    let (hwnd, _) = process::main_window(pid).ok_or_else(|| AppError::Invalid(tr!("That client has no window yet.")))?;
    match what {
        Show::Minimize => hide(hwnd),
        Show::Restore => unhide(pid, hwnd),
        Show::Focus => {
            let hwnd = window_to_change(pid)?;
            unhide(pid, hwnd);
            if !afk::to_front(hwnd) {
                return Err(AppError::Invalid(tr!("Windows didn't let RoALT bring that client to the front.")));
            }
        }
    }
    Ok(())
}

pub fn next_in_cycle(order: &[u32], front: Option<u32>, forward: bool) -> Option<u32> {
    let n = order.len();
    match front.and_then(|f| order.iter().position(|&p| p == f)) {
        Some(i) => Some(order[if forward { (i + 1) % n } else { (i + n - 1) % n }]),
        None if forward => order.first().copied(),
        None => order.last().copied(),
    }
}

static RESTORED_BY_CYCLE: Mutex<Option<u32>> = Mutex::new(None);

pub fn cycle(order: &[u32], forward: bool) {
    let mut restored = RESTORED_BY_CYCLE.lock().unwrap_or_else(|e| e.into_inner());
    let mut front = process::foreground_pid();
    let picked = (0..order.len()).find_map(|_| {
        let pid = next_in_cycle(order, front, forward)?;
        front = Some(pid);
        let was_min = process::main_window(pid).is_some_and(|w| w.1);
        match show(pid, Show::Focus) {
            Ok(()) => Some((pid, was_min)),
            Err(e) => {
                if was_min {
                    let _ = show(pid, Show::Minimize);
                }
                log::debug!("cycle: client {pid}: {e}");
                None
            }
        }
    });
    let Some((pid, was_min)) = picked else {
        log::info!("cycle: no client would come to the front");
        return;
    };
    if let Some(prev) = *restored
        && prev != pid
        && order.contains(&prev)
        && let Err(e) = show(prev, Show::Minimize)
    {
        log::debug!("cycle: could not minimize client {prev} again: {e}");
    }
    *restored = was_min.then_some(pid);
}

#[cfg(windows)]
static SAVED: Mutex<Vec<(String, u32, WINDOWPLACEMENT)>> = Mutex::new(Vec::new());

#[cfg(windows)]
fn saved() -> MutexGuard<'static, Vec<(String, u32, WINDOWPLACEMENT)>> {
    SAVED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn hide_on_launch(pid: u32) {
    let Some((hwnd, false)) = process::main_window(pid) else { return };
    let until = Instant::now() + LAUNCH_PICTURE_WAIT;
    while super::capture::last(hwnd, None, false).is_none() && !super::capture::unsupported(hwnd, false) && Instant::now() < until {
        super::capture::request(hwnd, LAUNCH_PICTURE_W, false);
        std::thread::sleep(Duration::from_millis(100));
    }
    hide(hwnd);
}

const LAUNCH_PICTURE_WAIT: Duration = Duration::from_secs(2);
const LAUNCH_PICTURE_W: u32 = 480;

#[cfg(windows)]
fn window_to_change(pid: u32) -> Result<HWND> {
    let (hwnd, _) = process::main_window(pid).ok_or_else(|| AppError::Invalid(tr!("That client has no window yet.")))?;
    if process::hung(pid) {
        return Err(AppError::Invalid(tr!("That client isn't responding.")));
    }
    Ok(hwnd)
}

// Windows enforces WM_GETMINMAXINFO only with a sizing frame or without WS_POPUP.
#[cfg(windows)]
fn borderless(style: u32) -> u32 {
    (style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0) | WS_POPUP.0
}

#[cfg(windows)]
pub fn drag_style(style: u32) -> u32 {
    (style & !WS_THICKFRAME.0) | WS_POPUP.0
}

#[cfg(windows)]
pub fn style_of(hwnd: HWND) -> isize {
    // SAFETY: reads one window's style.
    unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) }
}

#[cfg(windows)]
pub fn set_style(hwnd: HWND, style: isize) {
    // SAFETY: changes one top-level window's style; it answers with a message, as to a theme change.
    unsafe { SetWindowLongPtrW(hwnd, GWL_STYLE, style) };
}

#[cfg(windows)]
pub fn free_resize(hwnd: HWND, (x, y, w, h): (i32, i32, i32, i32), keep_place: bool) {
    super::resize::mark_small(hwnd);
    let id = hwnd.0 as isize;
    let mut ours = false;
    for _ in 0..RESIZE_WAITS {
        {
            let mut busy = RESIZING.lock().unwrap_or_else(|e| e.into_inner());
            if !busy.contains(&id) {
                busy.push(id);
                ours = true;
                break;
            }
        }
        std::thread::sleep(RESIZE_GAP);
    }
    if !ours {
        log::debug!("resize skipped: another resize of that window is still going");
        return;
    }
    let w = w.max(MIN_CLIENT_SIZE as i32);
    let h = h.max(MIN_CLIENT_SIZE as i32);
    // SAFETY: reads one window's state. Never strip styles or resize a minimized window: doing so
    // corrupts its restored geometry.
    if !unsafe { IsIconic(hwnd).as_bool() } {
        let style = style_of(hwnd);
        set_style(hwnd, borderless(style as u32) as isize);
        let place = if keep_place { SWP_NOMOVE } else { Default::default() };
        // SAFETY: window-manager calls on a top-level window.
        if let Err(e) = unsafe { SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | place) } {
            log::debug!("resize failed: {e}");
        }
        set_style(hwnd, style);
        // SAFETY: as above; only makes the frame follow the style again.
        let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) };
    }
    RESIZING.lock().unwrap_or_else(|e| e.into_inner()).retain(|b| *b != id);
}

#[cfg(windows)]
pub fn micro(id: &str, pid: u32, on: bool, size: (u32, u32)) -> Result<(u32, u32)> {
    let hwnd = window_to_change(pid)?;
    size_set_now(pid);
    if on {
        remember(id, pid, hwnd);
        normal(hwnd);
        // SAFETY: reads one window's state. If restoring from minimized didn't finish, skip the
        // resize now and let `unhide` / `keep_tiny` apply `size` once it is normal.
        if !unsafe { IsIconic(hwnd).as_bool() } {
            let (fw, fh) = frame_or_default(hwnd);
            free_resize(hwnd, (0, 0, size.0 as i32 + fw, size.1 as i32 + fh), true);
        }
        set_tiny(pid, Some(size));
    } else {
        set_tiny(pid, None);
        // SAFETY: reads one window's state.
        let minimized = unsafe { IsIconic(hwnd) }.as_bool();
        let before = {
            let mut s = saved();
            let at = s.iter().position(|(i, p, ..)| i == id && *p == pid);
            at.map(|at| s.remove(at).2)
        };
        if let Some(mut wp) = before {
            wp.showCmd = restore_cmd(wp.showCmd, (wp.flags & WPF_RESTORETOMAXIMIZED).0 != 0);
            // SAFETY: `wp` was filled by GetWindowPlacement for this window, its length set.
            unsafe { SetWindowPlacement(hwnd, &wp) }.map_err(|e| AppError::Internal(tr!("Could not resize that window: {why}", why = e.message())))?;
        } else if minimized || (style_of(hwnd) as u32) & WS_POPUP.0 != 0 {
            if minimized {
                un_iconify(hwnd);
            }
            if (style_of(hwnd) as u32) & WS_POPUP.0 != 0 {
                set_style(hwnd, (((style_of(hwnd) as u32) & !WS_POPUP.0) | WS_OVERLAPPEDWINDOW.0) as isize);
            }
            // SAFETY: as above.
            let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 1280, 720, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED) };
        }
    }
    client_size(hwnd).ok_or_else(|| AppError::Invalid(tr!("That client's window has closed.")))
}

#[cfg(windows)]
pub fn tile(clients: &[(String, u32)], area: Rect, micro: Option<(u32, u32)>) -> Vec<(String, Option<Small>)> {
    let wins: Vec<(&str, u32, HWND)> = clients
        .iter()
        .filter_map(|(id, pid)| match process::main_window(*pid) {
            Some((hwnd, false)) if !process::hung(*pid) => Some((id.as_str(), *pid, hwnd)),
            _ => None,
        })
        .collect();
    // Roblox windows share a style, so one frame size fits all.
    let fr = wins.first().and_then(|c| frame(c.2)).unwrap_or((0, 0));
    let cell = micro.map(|(w, h)| (w as i32 + fr.0, h as i32 + fr.1));
    let cells = grid(wins.len(), area, cell);
    let mut out = Vec::new();
    for (&(id, pid, _), &rect) in wins.iter().zip(&cells) {
        let small = micro.or_else(|| small_size((rect.2, rect.3), fr));
        match place(id, pid, rect, small) {
            Ok(()) => out.push((id.to_owned(), Some(small))),
            Err(e) => {
                log::debug!("tile: instance {id} skipped: {e}");
                out.push((id.to_owned(), None));
            }
        }
    }
    out
}

// Roblox's minimum client area (measured).
pub const ROBLOX_MIN: (u32, u32) = (816, 638);

pub fn small_size(cell: (i32, i32), frame: (i32, i32)) -> Option<(u32, u32)> {
    let (w, h) = ((cell.0 - frame.0).max(1) as u32, (cell.1 - frame.1).max(1) as u32);
    (w < ROBLOX_MIN.0 || h < ROBLOX_MIN.1).then_some((w, h))
}

pub type Rect = (i32, i32, i32, i32);
pub type Small = Option<(u32, u32)>;

pub fn slot_rect(layout: crate::model::WindowLayout, slot: usize, n: usize, area: Rect, frame: (i32, i32), micro: (u32, u32)) -> Option<(Rect, Option<(u32, u32)>)> {
    use crate::model::WindowLayout;
    match layout {
        WindowLayout::Off => None,
        WindowLayout::Fit => {
            let rect = *grid(n.max(slot + 1), area, None).get(slot)?;
            Some((rect, small_size((rect.2, rect.3), frame)))
        }
        WindowLayout::Tiny => {
            let cell = (micro.0 as i32 + frame.0, micro.1 as i32 + frame.1);
            Some((*grid(slot + 1, area, Some(cell)).get(slot)?, Some(micro)))
        }
    }
}

#[cfg(windows)]
pub fn frame_of(pid: u32) -> Option<(i32, i32)> {
    process::main_window(pid).filter(|w| !w.1).and_then(|(hwnd, _)| frame(hwnd))
}

#[cfg(windows)]
pub fn default_frame() -> (i32, i32) {
    use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
    use windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE;
    let mut r = RECT::default();
    // SAFETY: reads the system DPI and fills a local rect.
    match unsafe { AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPEDWINDOW, false, WINDOW_EX_STYLE(0), GetDpiForSystem()) } {
        Ok(()) => (r.right - r.left, r.bottom - r.top),
        Err(_) => (16, 39),
    }
}

#[cfg(windows)]
pub fn place(id: &str, pid: u32, rect: (i32, i32, i32, i32), small: Option<(u32, u32)>) -> Result<()> {
    let hwnd = window_to_change(pid)?;
    size_set_now(pid);
    if small.is_some() {
        remember(id, pid, hwnd);
    } else {
        saved().retain(|(i, p, _)| !(i == id && *p == pid));
    }
    normal(hwnd);
    free_resize(hwnd, rect, false);
    set_tiny(pid, small);
    Ok(())
}

pub fn grid(n: usize, area: (i32, i32, i32, i32), cell: Option<(i32, i32)>) -> Vec<(i32, i32, i32, i32)> {
    let (ax, ay, aw, ah) = area;
    if n == 0 || aw <= 0 || ah <= 0 {
        return Vec::new();
    }
    let (cols, cw, ch, per) = match cell {
        Some((cw, ch)) => {
            let (cw, ch) = (cw.max(1), ch.max(1));
            let cols = (aw / cw).max(1) as usize;
            (cols, cw, ch, cols * (ah / ch).max(1) as usize)
        }
        None => {
            let picture = |c: usize| (aw / c as i32).min(ah / n.div_ceil(c) as i32 * 4 / 3);
            let cols = (1..=n).fold(1, |best, c| if picture(c) > picture(best) { c } else { best });
            (cols, aw / cols as i32, ah / n.div_ceil(cols) as i32, n)
        }
    };
    (0..n)
        .map(|i| {
            let slot = i % per;
            (ax + (slot % cols) as i32 * cw, ay + (slot / cols) as i32 * ch, cw, ch)
        })
        .collect()
}

#[cfg(windows)]
pub fn restore_cmd(show_cmd: u32, to_maximized: bool) -> u32 {
    let max = SW_SHOWMAXIMIZED.0 as u32;
    if show_cmd == max || (show_cmd == SW_SHOWMINIMIZED.0 as u32 && to_maximized) { max } else { SW_SHOWNOACTIVATE.0 as u32 }
}

#[cfg(windows)]
fn remember(id: &str, pid: u32, hwnd: HWND) {
    let mut s = saved();
    if s.iter().any(|(i, p, _)| i == id && *p == pid) {
        return;
    }
    let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: reads one window's placement into a local with length set.
    match unsafe { GetWindowPlacement(hwnd, &mut wp) } {
        Ok(()) => s.push((id.to_owned(), pid, wp)),
        Err(e) => log::debug!("instance {id}: window placement not remembered: {e}"),
    }
}

#[cfg(windows)]
const OPEN_WAIT: Duration = Duration::from_secs(60);
#[cfg(windows)]
const OPEN_POLL: Duration = Duration::from_millis(50);

#[cfg(windows)]
fn monitor_rects(monitor: windows::Win32::Graphics::Gdi::HMONITOR) -> Option<(Rect, Rect)> {
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let rect = |r: RECT| (r.left, r.top, r.right - r.left, r.bottom - r.top);
    // SAFETY: fills a local MONITORINFO sized by cbSize.
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| (rect(info.rcMonitor), rect(info.rcWork)))
}

#[cfg(windows)]
pub fn open_on(pid: u32, area: Rect) {
    let watch = move || {
        let until = Instant::now() + OPEN_WAIT;
        let started = process::start_time(pid);
        while Instant::now() < until && started.is_some() && process::start_time(pid) == started {
            if let Some((hwnd, false)) = process::main_window(pid) {
                return move_into(hwnd, area);
            }
            std::thread::sleep(OPEN_POLL);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("open-on-monitor".into()).spawn(watch) {
        log::debug!("could not watch client {pid} for its window: {e}");
    }
}

#[cfg(windows)]
fn move_into(hwnd: HWND, area: Rect) {
    let window_rect = || {
        let mut r = RECT::default();
        // SAFETY: reads one window's rectangle into a local.
        unsafe { GetWindowRect(hwnd, &mut r) }.ok().map(|()| (r.left, r.top, r.right - r.left, r.bottom - r.top))
    };
    // SAFETY: reads one window's monitor.
    let Some((screen, work)) = monitor_rects(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }) else { return };
    if work == area {
        return;
    }
    let to = (area.0 + area.2 / 2, area.1 + area.3 / 2);
    // SAFETY: reads the monitor under a point.
    let target = monitor_rects(unsafe { MonitorFromPoint(POINT { x: to.0, y: to.1 }, MONITOR_DEFAULTTONEAREST) });
    // SAFETY: reads one top-level window's state.
    let zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let full = !zoomed && window_rect() == Some(screen);
    normal(hwnd);
    let Some((_, _, cw, ch)) = window_rect() else { return };
    let (x, y, w, h) = match target {
        Some((screen, work)) if full && work == area => screen,
        _ => area,
    };
    let (ww, wh) = if full { (w, h) } else { (cw.min(w), ch.min(h)) };
    // SAFETY: window-manager calls on a top-level window.
    unsafe {
        if let Err(e) = SetWindowPos(hwnd, None, x + (w - ww) / 2, y + (h - wh) / 2, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE) {
            return log::debug!("could not move a new client window to the monitor in use: {e}");
        }
        if zoomed {
            let _ = ShowWindowAsync(hwnd, SW_MAXIMIZE);
        }
    }
}

#[cfg(windows)]
fn normal(hwnd: HWND) {
    // SAFETY: reads one top-level window's state.
    if unsafe { IsIconic(hwnd).as_bool() } {
        un_iconify(hwnd);
    }
    // SAFETY: reads and sets one top-level window's state.
    if unsafe { IsZoomed(hwnd).as_bool() } {
        let _ = unsafe { ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) };
        for _ in 0..RESTORE_WAITS {
            if !unsafe { IsZoomed(hwnd).as_bool() } {
                return;
            }
            std::thread::sleep(RESTORE_GAP);
        }
    }
}

#[cfg(windows)]
fn frame(hwnd: HWND) -> Option<(i32, i32)> {
    // SAFETY: reads one window's state and rectangles into locals.
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let (mut w, mut c) = (RECT::default(), RECT::default());
    unsafe {
        GetWindowRect(hwnd, &mut w).ok()?;
        GetClientRect(hwnd, &mut c).ok()?;
    }
    if c.right <= 0 || c.bottom <= 0 {
        return None;
    }
    let (fw, fh) = (w.right - w.left - c.right, w.bottom - w.top - c.bottom);
    ((0..=128).contains(&fw) && (0..=128).contains(&fh)).then_some((fw, fh))
}

#[cfg(windows)]
fn frame_or_default(hwnd: HWND) -> (i32, i32) {
    frame(hwnd).unwrap_or_else(|| {
        if (style_of(hwnd) as u32) & WS_CAPTION.0 != 0 { default_frame() } else { (0, 0) }
    })
}

#[cfg(windows)]
pub fn client_in_frame(hwnd: HWND) -> Option<(RECT, RECT)> {
    let (mut client, mut frame, mut origin) = (RECT::default(), RECT::default(), POINT::default());
    // SAFETY: reads one window's state, rectangles and a point into locals of the sizes given.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return None;
        }
        GetClientRect(hwnd, &mut client).ok()?;
        ClientToScreen(hwnd, &mut origin).ok().ok()?;
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32).ok()?;
    }
    let client = RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom };
    (client.right > client.left && client.bottom > client.top).then_some((client, frame))
}

#[cfg(windows)]
fn client_size(hwnd: HWND) -> Option<(u32, u32)> {
    let mut r = RECT::default();
    // SAFETY: reads one window's client size into a local.
    unsafe { GetClientRect(hwnd, &mut r) }.ok()?;
    Some(((r.right - r.left).max(0) as u32, (r.bottom - r.top).max(0) as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_new_window_moves_into_the_area_and_keeps_its_size_or_fullscreen() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW};
        use windows::core::w;
        unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT {
            // SAFETY: the default for every message.
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let rect = |hwnd| {
            let mut r = RECT::default();
            // SAFETY: reads one window's rectangle into a local.
            unsafe { GetWindowRect(hwnd, &mut r) }.unwrap();
            (r.left, r.top, r.right - r.left, r.bottom - r.top)
        };
        // SAFETY: a private hidden window of this thread, destroyed here.
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: w!("roalt-test-move"), ..Default::default() });
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("roalt-test-move"), w!("t"), WS_OVERLAPPEDWINDOW, 0, 0, 800, 600, None, None, None, None).unwrap();
            move_into(hwnd, (50, 60, 400, 300));
            assert_eq!(rect(hwnd), (50, 60, 400, 300), "too big: cut to the area");
            move_into(hwnd, (50, 60, 1000, 900));
            assert_eq!(rect(hwnd), (350, 360, 400, 300), "fits: same size, centered");
            let (screen, _) = monitor_rects(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)).unwrap();
            SetWindowPos(hwnd, None, screen.0, screen.1, screen.2, screen.3, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            move_into(hwnd, (50, 60, 1000, 900));
            assert_eq!(rect(hwnd), (50, 60, 1000, 900), "fullscreen: fills where it goes");
            DestroyWindow(hwnd).unwrap();
        }
    }

    #[test]
    fn next_in_cycle_wraps_and_starts_at_an_end() {
        let order = [10, 20, 30];
        assert_eq!(next_in_cycle(&order, Some(20), true), Some(30));
        assert_eq!(next_in_cycle(&order, Some(30), true), Some(10));
        assert_eq!(next_in_cycle(&order, Some(10), false), Some(30));
        assert_eq!(next_in_cycle(&order, Some(20), false), Some(10));
        assert_eq!(next_in_cycle(&order, Some(99), true), Some(10));
        assert_eq!(next_in_cycle(&order, None, false), Some(30));
        assert_eq!(next_in_cycle(&[], Some(10), true), None);
        assert_eq!(next_in_cycle(&[], None, false), None);
        assert_eq!(next_in_cycle(&[7], Some(7), true), Some(7));
        assert_eq!(next_in_cycle(&[7], Some(7), false), Some(7));
    }

    #[cfg(windows)]
    unsafe extern "system" fn insists(hwnd: HWND, msg: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
        use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, MINMAXINFO, WM_GETMINMAXINFO};
        if msg == WM_GETMINMAXINFO {
            // SAFETY: for this message `l` points at the MINMAXINFO to fill in.
            unsafe { (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = windows::Win32::Foundation::POINT { x: 800, y: 600 } };
            return windows::Win32::Foundation::LRESULT(0);
        }
        // SAFETY: the default for everything else.
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    #[cfg(windows)]
    fn moved_size(toggle: bool, size_loop: bool, start: (i32, i32)) -> (i32, i32) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, PostMessageW, RegisterClassW, SC_MOVE, SC_SIZE, SendMessageW, WINDOW_EX_STYLE, WM_KEYDOWN, WM_SYSCOMMAND, WNDCLASSW, WS_VISIBLE};
        use windows::core::w;
        // SAFETY: a private window of this thread, destroyed at the end.
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(insists), lpszClassName: w!("roalt-test-moveloop"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("roalt-test-moveloop"), w!("t"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 1000, 800, None, None, None, None).unwrap();
            free_resize(hwnd, (100, 100, start.0, start.1), false);
            let h = hwnd.0 as isize;
            let keys = std::thread::spawn(move || {
                let hwnd = HWND(h as *mut _);
                std::thread::sleep(std::time::Duration::from_millis(400));
                if toggle {
                    set_style(hwnd, drag_style(style_of(hwnd) as u32) as isize);
                }
                // Windows' keyboard size loop: the first Right picks the right edge.
                let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(0x27), LPARAM(0));
                for _ in 0..5 {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(if size_loop { 0x25 } else { 0x27 }), LPARAM(0));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
                let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, WPARAM(0x0D), LPARAM(0));
            });
            SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(if size_loop { SC_SIZE } else { SC_MOVE } as usize)), Some(LPARAM(0)));
            keys.join().unwrap();
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r).unwrap();
            let size = (r.right - r.left, r.bottom - r.top);
            let moved = r.left != 100;
            DestroyWindow(hwnd).unwrap();
            println!("toggle {toggle} size_loop {size_loop}: size {size:?}, moved {moved}");
            size
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_size_just_set_is_left_alone() {
        const PID: u32 = 4_000_000_001;
        set_tiny(PID, None);
        let recent = TINY_TRIED.lock().unwrap().get(&PID).is_some_and(|t| t.elapsed() < TINY_RETRY);
        assert!(recent, "normal size or a big tile isn't undone by a sweep with an older list");
        TINY_TRIED.lock().unwrap().remove(&PID);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens a window: run on a desktop of its own"]
    fn move_loop_keeps_the_size_with_the_drag_style() {
        println!("without: {:?}", moved_size(false, false, (200, 150)));
        assert_eq!(moved_size(true, false, (200, 150)), (200, 150));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens a window: run on a desktop of its own"]
    fn size_loop_goes_below_the_minimum_with_the_drag_style() {
        println!("small, plain: {:?}", moved_size(false, true, (500, 400)));
        println!("small, drag style: {:?}", moved_size(true, true, (500, 400)));
        println!("big, plain: {:?}", moved_size(false, true, (900, 700)));
        println!("big, drag style: {:?}", moved_size(true, true, (900, 700)));
    }

    #[cfg(windows)]
    #[test]
    fn goes_below_the_windows_minimum_and_keeps_its_frame() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW};
        use windows::core::w;
        // SAFETY: a private hidden window of this thread, destroyed at the end.
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(insists), lpszClassName: w!("roalt-test-minsize"), ..Default::default() };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("roalt-test-minsize"), w!("t"), WS_OVERLAPPEDWINDOW, 0, 0, 1000, 800, None, None, None, None).unwrap();
            let before = style_of(hwnd);

            SetWindowPos(hwnd, None, 0, 0, 200, 150, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            let mut r = RECT::default();
            GetWindowRect(hwnd, &mut r).unwrap();
            assert_eq!(r.right - r.left, 800, "with a frame, Windows holds it to the minimum");

            free_resize(hwnd, (0, 0, 200, 150), true);
            GetWindowRect(hwnd, &mut r).unwrap();
            assert_eq!((r.right - r.left, r.bottom - r.top), (200, 150));
            assert_eq!(style_of(hwnd), before, "title bar and edges are back");
            assert!(frame(hwnd).unwrap().0 > 0, "and drawn");

            SetWindowPos(hwnd, None, 50, 50, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            GetWindowRect(hwnd, &mut r).unwrap();
            assert_eq!((r.right - r.left, r.bottom - r.top), (200, 150));
            DestroyWindow(hwnd).unwrap();
        }
    }

    #[test]
    fn one_slow_item_holds_up_only_itself() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static DONE: AtomicU32 = AtomicU32::new(0);
        let slow = |ms: u64| {
            std::thread::sleep(Duration::from_millis(ms));
            DONE.fetch_add(1, Ordering::SeqCst);
        };
        let at = Instant::now();
        assert!(!all_at_once(vec![1500, 0, 0, 0], Duration::from_millis(400), slow), "not all in time");
        assert!(at.elapsed() < Duration::from_millis(1000), "the wait has a limit");
        assert_eq!(DONE.load(Ordering::SeqCst), 3, "the others are done");
        assert!(all_at_once(vec![0, 0], Duration::from_secs(5), slow));
        assert!(all_at_once(Vec::<u64>::new(), Duration::ZERO, slow), "nothing to do");
    }

    #[cfg(windows)]
    #[test]
    fn a_parked_window_comes_back_the_same_size() {
        let r = back_from_park(RECT { left: -30_000, top: 40, right: -29_200, bottom: 640 });
        assert_eq!((r.left, r.top, r.right, r.bottom), (100, 100, 900, 700));
    }

    #[cfg(windows)]
    #[test]
    fn the_sweep_keeps_a_tiny_size_of_its_own_and_forgets_the_rest() {
        set_tiny(4_000_001, Some((100, 80)));
        sweep(&[(4_000_001, Some((320, 240))), (4_000_002, Some((320, 240))), (4_000_003, None)]);
        let of = |pid| tiny().iter().find(|e| e.pid == pid).map(|e| e.size);
        assert_eq!(of(4_000_001), Some((100, 80)), "the size it was made tiny at");
        assert_eq!(of(4_000_002), Some((320, 240)), "from before RoALT restarted");
        tiny().iter_mut().find(|e| e.pid == 4_000_001).unwrap().size = (500, 400);
        sweep(&[(4_000_001, Some((320, 240))), (4_000_002, Some((320, 240)))]);
        assert_eq!(of(4_000_001), Some((500, 400)), "a size the user dragged it to stays too");
        assert_eq!(of(4_000_003), None);
        sweep(&[(4_000_001, None)]);
        assert_eq!(of(4_000_001), Some((500, 400)), "just set: kept for the tracker to catch up");
        TINY_TRIED.lock().unwrap().remove(&4_000_001);
        sweep(&[(4_000_001, None)]);
        assert_eq!(of(4_000_001), None, "back to normal");
        assert_eq!(of(4_000_002), None, "gone");
    }

    #[test]
    fn says_why_there_is_no_live_picture() {
        assert_eq!(status_of(None, false, true), Status::NoWindow);
        assert_eq!(status_of(Some(true), true, false), Status::Minimized, "only a real minimize says so, old picture or not");
        assert_eq!(status_of(Some(true), false, true), Status::Minimized);
        assert_eq!(status_of(Some(false), true, true), Status::Live);
        assert_eq!(status_of(Some(false), false, false), Status::Pending, "a first frame or a timeout isn't minimized");
        assert_eq!(status_of(Some(false), false, true), Status::Unsupported);
    }

    #[test]
    fn sends_the_pixels_only_of_a_new_picture() {
        let at = Instant::now().checked_sub(std::time::Duration::from_secs(2)).unwrap();
        let shot = Shot { thumb: Arc::new(Thumb { width: 1, height: 2, rgba: vec![9; 8] }), seq: 7, at };
        let p = Preview { status: Status::Minimized, hidden: true, shot: Some(shot) };
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());

        let new = p.to_bytes(6);
        assert_eq!(new.len(), 24 + 8);
        assert_eq!((word(&new, 0), word(&new, 1), word(&new, 2), word(&new, 3), word(&new, 4)), (1, 2, 1, 1, 7));
        assert!(word(&new, 5) >= 2000, "the age");
        assert_eq!(&new[24..], [9; 8]);

        assert_eq!(p.to_bytes(7).len(), 24, "known: the header alone");
        let none = Preview { status: Status::NoWindow, hidden: false, shot: None }.to_bytes(0);
        assert_eq!(none.len(), 24);
        assert_eq!(word(&none, 2), 2);
    }

    #[test]
    fn layout_slots() {
        use crate::model::WindowLayout::*;
        let (area, frame, micro) = ((0, 0, 1920, 1040), (16, 39), (320, 240));
        assert_eq!(slot_rect(Off, 0, 4, area, frame, micro), None);
        let tiny = |slot, n| slot_rect(Tiny, slot, n, area, frame, micro).unwrap();
        assert_eq!(tiny(3, 4), tiny(3, 50));
        assert_eq!(tiny(3, 4), ((3 * 336, 0, 336, 279), Some(micro)));
        assert_eq!(tiny(15, 20).0, tiny(0, 20).0);
        for n in [1, 2, 6, 13] {
            for slot in 0..n {
                assert_eq!(slot_rect(Fit, slot, n, area, frame, micro).unwrap().0, grid(n, area, None)[slot]);
            }
        }
        assert_eq!(slot_rect(Fit, 0, 1, area, frame, micro).unwrap().1, None);
        assert_eq!(slot_rect(Fit, 0, 4, area, frame, micro).unwrap().1, Some((960 - 16, 520 - 39)));
        assert!(slot_rect(Fit, 5, 2, area, frame, micro).is_some());
        assert_eq!(small_size((816 + 16, 638 + 39), frame), None);
        assert_eq!(small_size((815 + 16, 638 + 39), frame), Some((815, 638)));
        assert_eq!(small_size((816 + 16, 637 + 39), frame), Some((816, 637)));
    }

    #[test]
    fn grids_fit_the_work_area() {
        let area = (0, 40, 1920, 1000);
        assert_eq!(grid(0, area, None), []);
        assert_eq!(grid(1, area, None), [(0, 40, 1920, 1000)]);
        assert_eq!(grid(2, area, None), [(0, 40, 960, 1000), (960, 40, 960, 1000)]);
        assert_eq!(grid(4, area, None)[3], (960, 540, 960, 500), "2 x 2");
        assert!(grid(12, area, None).iter().all(|&(x, y, w, h)| x >= 0 && x + w <= 1920 && y >= 40 && y + h <= 1040));
        let micro = grid(16, area, Some((336, 279)));
        assert_eq!(micro[4], (1344, 40, 336, 279));
        assert_eq!(micro[5], (0, 319, 336, 279));
        assert_eq!(micro[15], (0, 40, 336, 279));
        assert_eq!(grid(2, (0, 0, 100, 100), Some((300, 300))), [(0, 0, 300, 300), (0, 0, 300, 300)]);
    }

    #[cfg(windows)]
    #[test]
    fn placements_come_back_without_the_focus() {
        let (min, max, normal) = (SW_SHOWMINIMIZED.0 as u32, SW_SHOWMAXIMIZED.0 as u32, 1);
        let quiet = SW_SHOWNOACTIVATE.0 as u32;
        assert_eq!(restore_cmd(max, false), max);
        assert_eq!(restore_cmd(min, true), max);
        assert_eq!(restore_cmd(min, false), quiet);
        assert_eq!(restore_cmd(normal, false), quiet);
    }

    #[cfg(windows)]
    #[test]
    fn collapsed_tiny_sizes_are_rejected() {
        const PID: u32 = 4_000_000_099;
        for bad in [(0, 0), (1, 240), (240, 1), (15, 15)] {
            set_tiny(PID, Some(bad));
            assert!(!tiny().iter().any(|e| e.pid == PID), "{bad:?} must not be stored");
        }
        set_tiny(PID, Some((320, 240)));
        assert_eq!(tiny().iter().find(|e| e.pid == PID).map(|e| e.size), Some((320, 240)));
        set_tiny(PID, None);
        TINY_TRIED.lock().unwrap().remove(&PID);
    }
}
