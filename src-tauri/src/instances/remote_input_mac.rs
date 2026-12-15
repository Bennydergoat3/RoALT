//! macOS Remote Dashboard input injection via Quartz `CGEvent`.
//!
//! Requires Accessibility permission (`AXIsProcessTrusted`).
//! Maps phone joystick keys (W/A/S/D/Space) to virtual keycodes, finger 0 touch to left-mouse
//! clicks/drags, and camera drag to right-mouse drags with delta fields.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
    CGMouseButton, CGWarpMouseCursorPosition,
};
use uuid::Uuid;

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

fn mac_vk(key: MoveKey) -> u16 {
    match key {
        MoveKey::W => 13,
        MoveKey::A => 0,
        MoveKey::S => 1,
        MoveKey::D => 2,
        MoveKey::Jump => 49,
    }
}

struct Drag {
    owner: Uuid,
    pid: u32,
    wid: u32,
    at: CGPoint,
    seen: Instant,
}

struct TouchMouse {
    owner: Uuid,
    finger: u32,
    pid: u32,
    wid: u32,
    at: CGPoint,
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
                send_key(k.key, false);
            }
        }
        if let Some(d) = &self.drag
            && whose(d.owner)
        {
            let at = d.at;
            self.drag = None;
            post_mouse(CGEventType::RightMouseUp, CGMouseButton::Right, at, 0, 0);
            mark(&PRESSED, RIGHT_BUTTON, false);
        }
        if let Some(t) = &self.touch
            && whose(t.owner)
        {
            let at = t.at;
            self.touch = None;
            post_mouse(CGEventType::LeftMouseUp, CGMouseButton::Left, at, 0, 0);
            mark(&PRESSED, LEFT_BUTTON, false);
        }
    }

    fn expire(&mut self, now: Instant) {
        if self.touch.is_none() && self.keys.is_empty() && self.drag.is_none() {
            return;
        }
        let front = process::foreground_pid();
        let gone = |pid: u32, seen: Instant| front != Some(pid) || stale(seen, now);
        let lost: Vec<usize> = (0..self.keys.len()).rev().filter(|&i| gone(self.keys[i].pid, self.keys[i].seen)).collect();
        for i in lost {
            let k = self.keys.remove(i);
            if !self.keys.iter().any(|other| other.key == k.key) {
                send_key(k.key, false);
            }
        }
        if let Some(d) = &self.drag
            && gone(d.pid, d.seen)
        {
            let at = d.at;
            self.drag = None;
            post_mouse(CGEventType::RightMouseUp, CGMouseButton::Right, at, 0, 0);
            mark(&PRESSED, RIGHT_BUTTON, false);
        }
        if let Some(t) = &self.touch
            && gone(t.pid, t.seen)
        {
            let at = t.at;
            self.touch = None;
            post_mouse(CGEventType::LeftMouseUp, CGMouseButton::Left, at, 0, 0);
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
    CLOSED.load(Ordering::SeqCst) || crate::session::locked() || !crate::platform::accessibility_granted()
}

fn same_client(client: Client) -> bool {
    process::start_time(client.pid) == client.started
}

fn cursor_pos() -> CGPoint {
    CGEvent::new(None).map_or(CGPoint { x: 0.0, y: 0.0 }, |ev| CGEvent::location(Some(&ev)))
}

fn post_mouse(kind: CGEventType, button: CGMouseButton, at: CGPoint, dx: i64, dy: i64) {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState);
    let Some(ev) = CGEvent::new_mouse_event(source.as_deref(), kind, at, button) else {
        return;
    };
    if dx != 0 || dy != 0 {
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::MouseEventDeltaX, dx);
        CGEvent::set_integer_value_field(Some(&ev), CGEventField::MouseEventDeltaY, dy);
    }
    CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&ev));
}

fn send_key(key: MoveKey, down: bool) {
    mark(&PRESSED, key.bit(), down);
    afk::send_vk(mac_vk(key), down);
}

fn lift_pressed() {
    let pressed = PRESSED.swap(0, Ordering::SeqCst);
    for key in held_keys(pressed) {
        send_key(key, false);
    }
    let at = cursor_pos();
    if pressed & RIGHT_BUTTON != 0 {
        post_mouse(CGEventType::RightMouseUp, CGMouseButton::Right, at, 0, 0);
    }
    if pressed & LEFT_BUTTON != 0 {
        post_mouse(CGEventType::LeftMouseUp, CGMouseButton::Left, at, 0, 0);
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

fn point_in_window(wid: u32, x: f32, y: f32) -> Option<CGPoint> {
    let (wx, wy, ww, wh) = window::window_bounds(wid)?;
    if ww <= 1 || wh <= 1 {
        return None;
    }
    Some(CGPoint {
        x: f64::from(wx) + f64::from(x.clamp(0.0, 1.0)) * f64::from(ww - 1),
        y: f64::from(wy) + f64::from(y.clamp(0.0, 1.0)) * f64::from(wh - 1),
    })
}

fn handle_key(keys: &mut Vec<KeyHold>, owner: Uuid, client: Client, key: MoveKey, down: bool, repeat: bool) {
    let known = keys.iter().position(|k| k.owner == owner && k.key == key);
    match (down, known) {
        (true, Some(i)) => keys[i].seen = Instant::now(),
        (true, None) if repeat => {}
        (true, None) => {
            if !front(client) || blocked() {
                return;
            }
            let pressed = keys.iter().any(|k| k.key == key);
            keys.push(KeyHold { owner, key, pid: client.pid, seen: Instant::now() });
            if !pressed {
                send_key(key, true);
            }
        }
        (false, Some(i)) => {
            let k = keys.remove(i);
            if !keys.iter().any(|other| other.key == k.key) {
                send_key(k.key, false);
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
            let _ = CGWarpMouseCursorPosition(at);
            mark(&PRESSED, LEFT_BUTTON, true);
            post_mouse(CGEventType::LeftMouseDown, CGMouseButton::Left, at, 0, 0);
            *slot = Some(TouchMouse { owner, finger, pid: client.pid, wid, at, seen: Instant::now() });
        }
        (Phase::Move, Some(t)) if t.owner == owner && t.finger == finger => {
            if process::foreground_pid() != Some(t.pid) {
                let at = t.at;
                *slot = None;
                post_mouse(CGEventType::LeftMouseUp, CGMouseButton::Left, at, 0, 0);
                mark(&PRESSED, LEFT_BUTTON, false);
                return;
            }
            t.seen = Instant::now();
            if let Some(at) = point_in_window(t.wid, x, y) {
                let dx = (at.x - t.at.x).round() as i64;
                let dy = (at.y - t.at.y).round() as i64;
                t.at = at;
                post_mouse(CGEventType::LeftMouseDragged, CGMouseButton::Left, at, dx, dy);
            }
        }
        (Phase::Up, Some(t)) if t.owner == owner && t.finger == finger => {
            let at = point_in_window(t.wid, x, y).unwrap_or(t.at);
            *slot = None;
            post_mouse(CGEventType::LeftMouseUp, CGMouseButton::Left, at, 0, 0);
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
            let _ = CGWarpMouseCursorPosition(at);
            sleep(Duration::from_millis(15));
            if blocked() {
                return;
            }
            mark(&PRESSED, RIGHT_BUTTON, true);
            post_mouse(CGEventType::RightMouseDown, CGMouseButton::Right, at, 0, 0);
            *drag = Some(Drag { owner, pid: client.pid, wid, at, seen: Instant::now() });
        }
        DragStep::Turn => {
            let Some(d) = drag.as_mut() else { return };
            if process::foreground_pid() != Some(d.pid) {
                let at = d.at;
                *drag = None;
                post_mouse(CGEventType::RightMouseUp, CGMouseButton::Right, at, 0, 0);
                mark(&PRESSED, RIGHT_BUTTON, false);
                return;
            }
            d.seen = Instant::now();
            if let Some(at) = point_in_window(d.wid, x, y) {
                let dx = (at.x - d.at.x).round() as i64;
                let dy = (at.y - d.at.y).round() as i64;
                d.at = at;
                if dx != 0 || dy != 0 {
                    post_mouse(CGEventType::RightMouseDragged, CGMouseButton::Right, at, dx, dy);
                }
            }
        }
        DragStep::LetGo => {
            if let Some(d) = drag.take() {
                post_mouse(CGEventType::RightMouseUp, CGMouseButton::Right, d.at, 0, 0);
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

#[allow(dead_code)]
pub fn tap_key(client: Client, scan: u16) -> bool {
    let vk = match scan {
        0x11 => 13,
        0x1E => 0,
        0x1F => 1,
        0x20 => 2,
        0x39 => 49,
        0x64 => 105,
        _ => return false,
    };
    if !front(client) {
        return false;
    }
    afk::send_vk(vk, true);
    sleep(Duration::from_millis(50));
    afk::send_vk(vk, false);
    true
}
