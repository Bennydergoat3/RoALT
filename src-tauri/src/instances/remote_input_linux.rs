//! Linux Remote Dashboard input injection.
//!
//! Uses Cordial `devctl.sock` when available (works on X11 and Wayland without stealing focus)
//! and falls back to X11 `x11rb` XTest (`fake_input`) for Sober / X11 windows.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use uuid::Uuid;
use x11rb::connection::Connection;
use x11rb::protocol::xtest;
use x11rb::rust_connection::RustConnection;

use super::{
    Client, DragStep, Event, MoveKey, Phase, drag_step, free_slot, held_keys, mark, overdue,
    remember, runs, stale, superseded, take_slot,
};
use crate::instances::{afk, process, window};

const RESTORED: Duration = Duration::from_millis(300);
const KEEP_ALIVE: Duration = Duration::from_millis(60);
const STALE: Duration = Duration::from_millis(750);
const QUEUE: usize = 64;
const GONE_KEPT: usize = 256;
const LEFT_BUTTON: u8 = 1 << 6;
const RIGHT_BUTTON: u8 = 1 << 7;

const X11_KEY_PRESS: u8 = 2;
const X11_KEY_RELEASE: u8 = 3;
const X11_BUTTON_PRESS: u8 = 4;
const X11_BUTTON_RELEASE: u8 = 5;
const X11_MOTION_NOTIFY: u8 = 6;

fn x11_keycode(key: MoveKey) -> u8 {
    match key {
        MoveKey::W => 25,
        MoveKey::A => 38,
        MoveKey::S => 39,
        MoveKey::D => 40,
        MoveKey::Jump => 65,
    }
}

fn devctl_key_name(key: MoveKey) -> &'static str {
    match key {
        MoveKey::W => "W",
        MoveKey::A => "A",
        MoveKey::S => "S",
        MoveKey::D => "D",
        MoveKey::Jump => "Space",
    }
}

fn scan_to_x11(scan: u16) -> Option<u8> {
    (1..=120).contains(&scan).then_some((scan + 8) as u8)
}

fn devctl_send(pid: u32, line: &str) -> bool {
    let Some(sock) = crate::launcher::client::devctl_socket_for_pid(pid) else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect(&sock) else { return false };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    writeln!(stream, "{line}").is_ok()
}

fn x11_fake(ev_type: u8, detail: u8, root_x: i16, root_y: i16) {
    let Ok((conn, screen_num)) = RustConnection::connect(None) else { return };
    let root = conn.setup().roots[screen_num].root;
    let _ = xtest::fake_input(&conn, ev_type, detail, 0, root, root_x, root_y, 0);
    let _ = conn.flush();
    afk::mark_ours();
}

struct Drag {
    owner: Uuid,
    pid: u32,
    wid: u32,
    at: (i16, i16),
    seen: Instant,
}

struct TouchMouse {
    owner: Uuid,
    finger: u32,
    pid: u32,
    wid: u32,
    at: (i16, i16),
    seen: Instant,
}

struct KeyHold {
    owner: Uuid,
    key: MoveKey,
    pid: u32,
    seen: Instant,
}

#[derive(Default)]
struct Held {
    touch: Option<TouchMouse>,
    keys: Vec<KeyHold>,
    drag: Option<Drag>,
}

impl Held {
    fn release(&mut self, whose: impl Fn(Uuid) -> bool) {
        let mine: Vec<usize> = (0..self.keys.len()).rev().filter(|&i| whose(self.keys[i].owner)).collect();
        for i in mine {
            let k = self.keys.remove(i);
            if !self.keys.iter().any(|other| other.key == k.key) {
                send_key(k.pid, k.key, false);
            }
        }
        if let Some(d) = &self.drag
            && whose(d.owner)
        {
            let at = d.at;
            self.drag = None;
            x11_fake(X11_BUTTON_RELEASE, 3, at.0, at.1);
            mark(&PRESSED, RIGHT_BUTTON, false);
        }
        if let Some(t) = &self.touch
            && whose(t.owner)
        {
            let at = t.at;
            self.touch = None;
            x11_fake(X11_BUTTON_RELEASE, 1, at.0, at.1);
            mark(&PRESSED, LEFT_BUTTON, false);
        }
    }

    fn expire(&mut self, now: Instant) {
        if self.touch.is_none() && self.keys.is_empty() && self.drag.is_none() {
            return;
        }
        let front = process::foreground_pid();
        let gone = |pid: u32, seen: Instant| (front.is_some() && front != Some(pid)) || stale(seen, now);
        let lost: Vec<usize> = (0..self.keys.len()).rev().filter(|&i| gone(self.keys[i].pid, self.keys[i].seen)).collect();
        for i in lost {
            let k = self.keys.remove(i);
            if !self.keys.iter().any(|other| other.key == k.key) {
                send_key(k.pid, k.key, false);
            }
        }
        if let Some(d) = &self.drag
            && gone(d.pid, d.seen)
        {
            let at = d.at;
            self.drag = None;
            x11_fake(X11_BUTTON_RELEASE, 3, at.0, at.1);
            mark(&PRESSED, RIGHT_BUTTON, false);
        }
        if let Some(t) = &self.touch
            && gone(t.pid, t.seen)
        {
            let at = t.at;
            self.touch = None;
            x11_fake(X11_BUTTON_RELEASE, 1, at.0, at.1);
            mark(&PRESSED, LEFT_BUTTON, false);
        }
    }
}

type Queued = (u32, u64, Uuid, Event);

static CLOSED: AtomicBool = AtomicBool::new(false);
static HOLDING: AtomicBool = AtomicBool::new(false);
static QUEUED: Mutex<Vec<(Uuid, usize, usize)>> = Mutex::new(Vec::new());
static GENERATION: AtomicU32 = AtomicU32::new(0);
static SEQ: AtomicU64 = AtomicU64::new(0);
static TX: OnceLock<SyncSender<Queued>> = OnceLock::new();
static LEFT: Mutex<Vec<(Uuid, u64)>> = Mutex::new(Vec::new());
static LET_GO_AT: Mutex<u32> = Mutex::new(0);
static LET_GO: Condvar = Condvar::new();
static PRESSED: AtomicU8 = AtomicU8::new(0);
static BUSY_UNTIL: AtomicU64 = AtomicU64::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();

fn clock_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

fn busy_for(wait: Duration) {
    BUSY_UNTIL.store(clock_ms() + wait.as_millis() as u64, Ordering::SeqCst);
}

fn blocked() -> bool {
    CLOSED.load(Ordering::SeqCst) || crate::session::locked()
}

fn same_client(client: Client) -> bool {
    process::start_time(client.pid) == client.started
}

fn send_key(pid: u32, key: MoveKey, down: bool) {
    mark(&PRESSED, key.bit(), down);
    let state = if down { "down" } else { "up" };
    if devctl_send(pid, &format!("key {} {state}", devctl_key_name(key))) {
        afk::mark_ours();
        return;
    }
    x11_fake(if down { X11_KEY_PRESS } else { X11_KEY_RELEASE }, x11_keycode(key), 0, 0);
}

fn lift_pressed() {
    let pressed = PRESSED.swap(0, Ordering::SeqCst);
    for key in held_keys(pressed) {
        x11_fake(X11_KEY_RELEASE, x11_keycode(key), 0, 0);
    }
    if pressed & RIGHT_BUTTON != 0 {
        x11_fake(X11_BUTTON_RELEASE, 3, 0, 0);
    }
    if pressed & LEFT_BUTTON != 0 {
        x11_fake(X11_BUTTON_RELEASE, 1, 0, 0);
    }
}

fn front(client: Client) -> bool {
    if !same_client(client) || process::hung(client.pid) {
        return false;
    }
    let Some((wid, minimized)) = process::main_window(client.pid) else { return false };
    if !minimized && process::foreground_pid() == Some(client.pid) {
        return !blocked();
    }
    if minimized {
        busy_for(STALE + window::UNHIDE_TIME + RESTORED);
        window::unhide(client.pid, wid);
        sleep(RESTORED);
        busy_for(STALE);
    }
    if blocked() {
        return false;
    }
    window::activate_pid(client.pid) && !blocked()
}

fn point_in_window(wid: u32, x: f32, y: f32) -> Option<(i16, i16)> {
    let (wx, wy, ww, wh) = window::window_bounds(wid)?;
    if ww <= 1 || wh <= 1 {
        return None;
    }
    let px = (f64::from(wx) + f64::from(x.clamp(0.0, 1.0)) * f64::from(ww - 1)).round() as i16;
    let py = (f64::from(wy) + f64::from(y.clamp(0.0, 1.0)) * f64::from(wh - 1)).round() as i16;
    Some((px, py))
}

fn handle_key(keys: &mut Vec<KeyHold>, owner: Uuid, client: Client, key: MoveKey, down: bool, repeat: bool) {
    let known = keys.iter().position(|k| k.owner == owner && k.key == key);
    match (down, known) {
        (true, Some(i)) => keys[i].seen = Instant::now(),
        (true, None) if repeat => {}
        (true, None) => {
            if crate::launcher::client::devctl_socket_for_pid(client.pid).is_none() && (!front(client) || blocked()) {
                return;
            }
            let pressed = keys.iter().any(|k| k.key == key);
            keys.push(KeyHold { owner, key, pid: client.pid, seen: Instant::now() });
            if !pressed {
                send_key(client.pid, key, true);
            }
        }
        (false, Some(i)) => {
            let k = keys.remove(i);
            if !keys.iter().any(|other| other.key == k.key) {
                send_key(k.pid, k.key, false);
            }
        }
        (false, None) => {}
    }
}

fn handle_touch(slot: &mut Option<TouchMouse>, owner: Uuid, client: Client, finger: u32, x: f32, y: f32, phase: Phase) {
    match (phase, slot.as_mut()) {
        (Phase::Down, None) => {
            if !front(client) {
                return;
            }
            let Some((wid, _)) = process::main_window(client.pid) else { return };
            let Some(at) = point_in_window(wid, x, y) else { return };
            if blocked() {
                return;
            }
            x11_fake(X11_MOTION_NOTIFY, 0, at.0, at.1);
            mark(&PRESSED, LEFT_BUTTON, true);
            x11_fake(X11_BUTTON_PRESS, 1, at.0, at.1);
            *slot = Some(TouchMouse { owner, finger, pid: client.pid, wid, at, seen: Instant::now() });
        }
        (Phase::Move, Some(t)) if t.owner == owner && t.finger == finger => {
            if process::foreground_pid().is_some_and(|p| p != t.pid) {
                let at = t.at;
                *slot = None;
                x11_fake(X11_BUTTON_RELEASE, 1, at.0, at.1);
                mark(&PRESSED, LEFT_BUTTON, false);
                return;
            }
            t.seen = Instant::now();
            if let Some(at) = point_in_window(t.wid, x, y) {
                t.at = at;
                x11_fake(X11_MOTION_NOTIFY, 0, at.0, at.1);
            }
        }
        (Phase::Up, Some(t)) if t.owner == owner && t.finger == finger => {
            let at = point_in_window(t.wid, x, y).unwrap_or(t.at);
            *slot = None;
            x11_fake(X11_BUTTON_RELEASE, 1, at.0, at.1);
            mark(&PRESSED, LEFT_BUTTON, false);
        }
        _ => {}
    }
}

fn handle_camera(drag: &mut Option<Drag>, owner: Uuid, client: Client, x: f32, y: f32, phase: Phase) {
    match drag_step(drag.as_ref().map(|d| (d.owner, d.pid)), owner, client.pid, phase) {
        DragStep::Ignore => {}
        DragStep::Start => {
            if !front(client) {
                return;
            }
            let Some((wid, _)) = process::main_window(client.pid) else { return };
            let Some(at) = point_in_window(wid, x, y) else { return };
            x11_fake(X11_MOTION_NOTIFY, 0, at.0, at.1);
            sleep(Duration::from_millis(15));
            if blocked() {
                return;
            }
            mark(&PRESSED, RIGHT_BUTTON, true);
            x11_fake(X11_BUTTON_PRESS, 3, at.0, at.1);
            *drag = Some(Drag { owner, pid: client.pid, wid, at, seen: Instant::now() });
        }
        DragStep::Turn => {
            let Some(d) = drag.as_mut() else { return };
            if process::foreground_pid().is_some_and(|p| p != d.pid) {
                let at = d.at;
                *drag = None;
                x11_fake(X11_BUTTON_RELEASE, 3, at.0, at.1);
                mark(&PRESSED, RIGHT_BUTTON, false);
                return;
            }
            d.seen = Instant::now();
            if let Some(at) = point_in_window(d.wid, x, y) {
                d.at = at;
                x11_fake(X11_MOTION_NOTIFY, 0, at.0, at.1);
            }
        }
        DragStep::LetGo => {
            if let Some(d) = drag.take() {
                x11_fake(X11_BUTTON_RELEASE, 3, d.at.0, d.at.1);
                mark(&PRESSED, RIGHT_BUTTON, false);
            }
        }
    }
}

fn worker() -> &'static SyncSender<Queued> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Queued>(QUEUE);
        let started = std::thread::Builder::new().name("remote-input".into()).spawn(move || {
            let mut held = Held::default();
            let mut generation = GENERATION.load(Ordering::SeqCst);
            let mut released: Vec<(Uuid, u64)> = Vec::new();
            loop {
                let next = rx.recv_timeout(KEEP_ALIVE);
                busy_for(STALE);
                let now_generation = GENERATION.load(Ordering::SeqCst);
                if now_generation != generation {
                    generation = now_generation;
                    held.release(|_| true);
                    *LET_GO_AT.lock().unwrap_or_else(PoisonError::into_inner) = generation;
                    LET_GO.notify_all();
                }
                let left = std::mem::take(&mut *LEFT.lock().unwrap_or_else(PoisonError::into_inner));
                if !left.is_empty() {
                    held.release(|owner| left.iter().any(|&(o, _)| o == owner));
                    for (owner, at) in left {
                        remember(&mut released, owner, at);
                    }
                    let over = released.len().saturating_sub(GONE_KEPT);
                    released.drain(..over);
                }
                let locked = blocked();
                if locked {
                    held.release(|_| true);
                }
                if let Ok((_, _, device, ev)) = &next {
                    free_slot(&mut QUEUED.lock().unwrap_or_else(PoisonError::into_inner), *device, ev.is_release());
                }
                match next {
                    Ok((g, seq, _, ev)) if g != generation || superseded(&released, ev.owner(), seq) || !runs(&ev, locked) => {}
                    Ok((_, _, _, Event::Key { owner, client, key, down, repeat })) => handle_key(&mut held.keys, owner, client, key, down, repeat),
                    Ok((_, _, _, Event::Camera { owner, client, x, y, phase })) => handle_camera(&mut held.drag, owner, client, x, y, phase),
                    Ok((_, _, _, Event::Touch { owner, client, finger, x, y, phase })) => {
                        handle_touch(&mut held.touch, owner, client, finger, x, y, phase);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                held.expire(Instant::now());
                HOLDING.store(held.touch.is_some() || !held.keys.is_empty() || held.drag.is_some(), Ordering::SeqCst);
                BUSY_UNTIL.store(0, Ordering::SeqCst);
            }
        });
        if let Err(e) = started {
            log::warn!("remote input off: {e}");
        }
        let _ = std::thread::Builder::new().name("remote-input-deadman".into()).spawn(|| {
            let mut fired = 0;
            loop {
                sleep(KEEP_ALIVE);
                if overdue(BUSY_UNTIL.load(Ordering::SeqCst), &mut fired, clock_ms()) {
                    log::warn!("remote input: the input thread is stuck; letting go of everything");
                    release_all();
                    lift_pressed();
                    HOLDING.store(false, Ordering::SeqCst);
                }
            }
        });
        tx
    })
}

fn send(device: Uuid, event: Event) -> bool {
    if CLOSED.load(Ordering::SeqCst) {
        return false;
    }
    let (owner, release) = (event.owner(), event.is_release());
    if !take_slot(&mut QUEUED.lock().unwrap_or_else(PoisonError::into_inner), device, release) {
        if release {
            release_owner(owner);
        }
        return release;
    }
    let seq = SEQ.fetch_add(1, Ordering::SeqCst);
    let Err(e) = worker().try_send((GENERATION.load(Ordering::SeqCst), seq, device, event)) else {
        return true;
    };
    free_slot(&mut QUEUED.lock().unwrap_or_else(PoisonError::into_inner), device, release);
    if release && matches!(e, TrySendError::Full(_)) {
        release_owner(owner);
        return true;
    }
    false
}

pub fn holding() -> bool {
    HOLDING.load(Ordering::SeqCst)
}

pub fn touch(owner: Uuid, device: Uuid, client: Client, finger: u32, x: f32, y: f32, phase: Phase) -> bool {
    send(device, Event::Touch { owner, client, finger, x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0), phase })
}

pub fn camera_drag(owner: Uuid, device: Uuid, client: Client, x: f32, y: f32, phase: Phase) -> bool {
    send(device, Event::Camera { owner, client, x: x.clamp(0.0, 1.0), y: y.clamp(0.0, 1.0), phase })
}

pub fn key(owner: Uuid, device: Uuid, client: Client, key: MoveKey, down: bool, repeat: bool) -> bool {
    send(device, Event::Key { owner, client, key, down, repeat })
}

pub fn release_all() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

pub fn release_owner(owner: Uuid) {
    if TX.get().is_none() {
        return;
    }
    let at = SEQ.load(Ordering::SeqCst);
    remember(&mut LEFT.lock().unwrap_or_else(PoisonError::into_inner), owner, at);
}

pub fn release_now(wait: Duration) {
    CLOSED.store(true, Ordering::SeqCst);
    if TX.get().is_none() {
        return;
    }
    let target = GENERATION.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let done = LET_GO_AT.lock().unwrap_or_else(PoisonError::into_inner);
    drop(LET_GO.wait_timeout_while(done, wait, |at| (at.wrapping_sub(target) as i32) < 0));
    lift_pressed();
}

pub fn tap_key(client: Client, scan: u16) -> bool {
    let Some(kc) = scan_to_x11(scan) else { return false };
    if blocked() || !front(client) {
        return false;
    }
    x11_fake(X11_KEY_PRESS, kc, 0, 0);
    sleep(Duration::from_millis(35));
    x11_fake(X11_KEY_RELEASE, kc, 0, 0);
    true
}
