//! macOS Roblox window lookup, bounds, focus, minimize/restore, tiling, and micro resize
//! via CoreGraphics (`CGWindowListCopyWindowInfo`) + Accessibility (`AXUIElement`) + AppKit.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFNumberType, CGPoint, CGRect, CGSize, CFString,
    kCFBooleanFalse, kCFBooleanTrue,
};
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, CGRectMakeWithDictionaryRepresentation,
    kCGWindowBounds, kCGWindowIsOnscreen, kCGWindowLayer, kCGWindowNumber, kCGWindowOwnerPID,
};

use super::{Rect, Show, Small, grid, small_size};
use crate::error::{AppError, Result};
use crate::instances::process;

const K_AX_VALUE_CGPOINT_TYPE: u32 = 1;
const K_AX_VALUE_CGSIZE_TYPE: u32 = 2;
const ACTIVATE_WAIT: Duration = Duration::from_millis(500);
const MAC_TITLEBAR_H: i32 = 28;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
    fn CFRetain(cf: *const c_void) -> *const c_void;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: libc::pid_t) -> *mut c_void;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: &CFString,
        value: *mut *const c_void,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: *const c_void,
        attribute: &CFString,
        value: *const c_void,
    ) -> i32;
    fn AXUIElementPerformAction(element: *const c_void, action: &CFString) -> i32;
    fn AXValueCreate(the_type: u32, value_ptr: *const c_void) -> *mut c_void;
    fn AXValueGetValue(value: *const c_void, the_type: u32, value_ptr: *mut c_void) -> bool;
}

struct OwnedCf(*const c_void);

impl OwnedCf {
    fn new(ptr: *const c_void) -> Option<Self> {
        (!ptr.is_null()).then_some(Self(ptr))
    }

    fn as_ptr(&self) -> *const c_void {
        self.0
    }
}

impl Drop for OwnedCf {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: every OwnedCf holds a +1 retained CF object.
            unsafe { CFRelease(self.0) };
        }
    }
}

fn dict_i32(dict: &CFDictionary, key: &CFString) -> Option<i32> {
    // SAFETY: `key` is a valid CFString; returned pointer is borrowed from `dict`.
    let val = unsafe { dict.value((key as *const CFString).cast()) };
    if val.is_null() {
        return None;
    }
    let mut out: i32 = 0;
    // SAFETY: CoreGraphics window dictionary numeric keys are CFNumber.
    let ok = unsafe { (*(val as *const CFNumber)).value(CFNumberType::SInt32Type, (&raw mut out).cast()) };
    ok.then_some(out)
}

fn dict_bool(dict: &CFDictionary, key: &CFString) -> Option<bool> {
    // SAFETY: `key` is a valid CFString; returned pointer is borrowed from `dict`.
    let val = unsafe { dict.value((key as *const CFString).cast()) };
    if val.is_null() {
        return None;
    }
    // SAFETY: CoreGraphics `kCGWindowIsOnscreen` is a CFBoolean.
    Some(unsafe { (*(val as *const CFBoolean)).value() })
}

fn dict_bounds(dict: &CFDictionary) -> Option<CGRect> {
    // SAFETY: `kCGWindowBounds` maps to a CFDictionary representation of CGRect.
    let val = unsafe { dict.value((kCGWindowBounds as *const CFString).cast()) };
    if val.is_null() {
        return None;
    }
    let mut rect = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width: 0.0, height: 0.0 },
    };
    // SAFETY: valid CFDictionary reference and local `rect` out pointer.
    let ok = unsafe { CGRectMakeWithDictionaryRepresentation(Some(&*(val as *const CFDictionary)), &raw mut rect) };
    ok.then_some(rect)
}

fn ax_copy(element: *const c_void, attr: &'static str) -> Option<OwnedCf> {
    let key = CFString::from_static_str(attr);
    let mut out: *const c_void = std::ptr::null();
    // SAFETY: copies attribute into `out` with +1 retain on success (`0 == kAXErrorSuccess`).
    let err = unsafe { AXUIElementCopyAttributeValue(element, &key, &raw mut out) };
    if err == 0 { OwnedCf::new(out) } else { None }
}

fn ax_main_window(pid: u32) -> Option<OwnedCf> {
    if !crate::platform::accessibility_granted() {
        return None;
    }
    // SAFETY: returns +1 retained AXUIElement for `pid`.
    let app = OwnedCf::new(unsafe { AXUIElementCreateApplication(pid as libc::pid_t) }.cast())?;
    if let Some(win) = ax_copy(app.as_ptr(), "AXMainWindow")
        .or_else(|| ax_copy(app.as_ptr(), "AXFocusedWindow"))
    {
        return Some(win);
    }
    let list = ax_copy(app.as_ptr(), "AXWindows")?;
    // SAFETY: `AXWindows` is a CFArray of AXUIElementRef.
    let arr = unsafe { &*(list.as_ptr() as *const CFArray) };
    if arr.count() <= 0 {
        return None;
    }
    // SAFETY: index 0 is in range; CFRetain so the element outlives `list`.
    let first = unsafe { arr.value_at_index(0) };
    if first.is_null() {
        return None;
    }
    // SAFETY: `first` is a valid CFTypeRef from `arr`.
    OwnedCf::new(unsafe { CFRetain(first) })
}

fn ax_is_minimized(pid: u32) -> Option<bool> {
    let win = ax_main_window(pid)?;
    let val = ax_copy(win.as_ptr(), "AXMinimized")?;
    // SAFETY: `AXMinimized` is a CFBoolean.
    Some(unsafe { (*(val.as_ptr() as *const CFBoolean)).value() })
}

fn ax_set_minimized(pid: u32, minimized: bool) -> bool {
    let Some(win) = ax_main_window(pid) else { return false };
    let key = CFString::from_static_str("AXMinimized");
    // SAFETY: kCFBooleanTrue / kCFBooleanFalse are static CoreFoundation singletons.
    let val: *const c_void = unsafe {
        let b = if minimized { kCFBooleanTrue } else { kCFBooleanFalse };
        match b {
            Some(r) => (r as *const CFBoolean).cast(),
            None => return false,
        }
    };
    // SAFETY: valid AX window, CFString key, and CFBoolean value.
    unsafe { AXUIElementSetAttributeValue(win.as_ptr(), &key, val) == 0 }
}

fn ax_get_frame(pid: u32) -> Option<Rect> {
    let win = ax_main_window(pid)?;
    let pos_val = ax_copy(win.as_ptr(), "AXPosition")?;
    let size_val = ax_copy(win.as_ptr(), "AXSize")?;
    let mut pt = CGPoint { x: 0.0, y: 0.0 };
    let mut sz = CGSize { width: 0.0, height: 0.0 };
    // SAFETY: extracts CGPoint and CGSize from AXValueRef into locals.
    let ok = unsafe {
        AXValueGetValue(pos_val.as_ptr(), K_AX_VALUE_CGPOINT_TYPE, (&raw mut pt).cast())
            && AXValueGetValue(size_val.as_ptr(), K_AX_VALUE_CGSIZE_TYPE, (&raw mut sz).cast())
    };
    ok.then_some((pt.x.round() as i32, pt.y.round() as i32, sz.width.round() as i32, sz.height.round() as i32))
}

fn ax_set_frame(pid: u32, (x, y, w, h): Rect, keep_place: bool) -> bool {
    let Some(win) = ax_main_window(pid) else { return false };
    let mut ok = true;
    if !keep_place {
        let pt = CGPoint { x: f64::from(x), y: f64::from(y) };
        if let Some(val) = OwnedCf::new(unsafe { AXValueCreate(K_AX_VALUE_CGPOINT_TYPE, (&raw const pt).cast()) }.cast()) {
            let key = CFString::from_static_str("AXPosition");
            ok &= unsafe { AXUIElementSetAttributeValue(win.as_ptr(), &key, val.as_ptr()) == 0 };
        }
    }
    let sz = CGSize { width: f64::from(w.max(16)), height: f64::from(h.max(16)) };
    if let Some(val) = OwnedCf::new(unsafe { AXValueCreate(K_AX_VALUE_CGSIZE_TYPE, (&raw const sz).cast()) }.cast()) {
        let key = CFString::from_static_str("AXSize");
        ok &= unsafe { AXUIElementSetAttributeValue(win.as_ptr(), &key, val.as_ptr()) == 0 };
    }
    if !keep_place {
        let pt = CGPoint { x: f64::from(x), y: f64::from(y) };
        if let Some(val) = OwnedCf::new(unsafe { AXValueCreate(K_AX_VALUE_CGPOINT_TYPE, (&raw const pt).cast()) }.cast()) {
            let key = CFString::from_static_str("AXPosition");
            let _ = unsafe { AXUIElementSetAttributeValue(win.as_ptr(), &key, val.as_ptr()) };
        }
    }
    ok
}

fn ax_raise(pid: u32) {
    if let Some(win) = ax_main_window(pid) {
        let action = CFString::from_static_str("AXRaise");
        // SAFETY: valid AX window and static action name.
        let _ = unsafe { AXUIElementPerformAction(win.as_ptr(), &action) };
    }
}

pub(crate) fn mac_main_window(pid: u32) -> Option<(u32, bool)> {
    let list = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionAll | CGWindowListOption::ExcludeDesktopElements,
        0,
    )?;
    let count = list.count();
    let mut best: Option<(u32, bool, f64)> = None;
    for i in 0..count {
        // SAFETY: `i` is in `0..count`; entries in CGWindowListCopyWindowInfo are CFDictionary.
        let ptr = unsafe { list.value_at_index(i) };
        if ptr.is_null() {
            continue;
        }
        // SAFETY: `ptr` is a non-null CFDictionary owned by `list`.
        let dict = unsafe { &*(ptr as *const CFDictionary) };
        if dict_i32(dict, unsafe { kCGWindowOwnerPID }) != Some(pid as i32) {
            continue;
        }
        if dict_i32(dict, unsafe { kCGWindowLayer }) != Some(0) {
            continue;
        }
        let Some(wid) = dict_i32(dict, unsafe { kCGWindowNumber }).filter(|&n| n > 0) else {
            continue;
        };
        let Some(bounds) = dict_bounds(dict) else { continue };
        if bounds.size.width < 50.0 || bounds.size.height < 50.0 {
            continue;
        }
        let onscreen = dict_bool(dict, unsafe { kCGWindowIsOnscreen }).unwrap_or(false);
        let area = bounds.size.width * bounds.size.height;
        let better = match best {
            None => true,
            Some((_, prev_on, prev_area)) => (onscreen && !prev_on) || (onscreen == prev_on && area > prev_area),
        };
        if better {
            best = Some((wid as u32, onscreen, area));
        }
    }
    let (wid, onscreen, _) = best?;
    let hidden = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
        .is_some_and(|a| a.isHidden());
    let minimized = ax_is_minimized(pid).unwrap_or(!onscreen) || hidden;
    Some((wid, minimized))
}

pub(crate) fn window_bounds(wid: u32) -> Option<Rect> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, wid)?;
    if list.count() <= 0 {
        return None;
    }
    // SAFETY: index 0 is in range; entry is a CFDictionary.
    let ptr = unsafe { list.value_at_index(0) };
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is a valid CFDictionary owned by `list`.
    let dict = unsafe { &*(ptr as *const CFDictionary) };
    let r = dict_bounds(dict)?;
    Some((
        r.origin.x.round() as i32,
        r.origin.y.round() as i32,
        r.size.width.round() as i32,
        r.size.height.round() as i32,
    ))
}

fn pid_of_window(wid: u32) -> Option<u32> {
    let list = CGWindowListCopyWindowInfo(CGWindowListOption::OptionIncludingWindow, wid)?;
    if list.count() <= 0 {
        return None;
    }
    // SAFETY: index 0 is in range; entry is a CFDictionary.
    let ptr = unsafe { list.value_at_index(0) };
    if ptr.is_null() {
        return None;
    }
    // SAFETY: `ptr` is a valid CFDictionary owned by `list`.
    let dict = unsafe { &*(ptr as *const CFDictionary) };
    dict_i32(dict, unsafe { kCGWindowOwnerPID }).filter(|&p| p > 0).map(|p| p as u32)
}

pub fn activate_pid(pid: u32) -> bool {
    let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) else {
        return false;
    };
    let _ = app.unhide();
    ax_set_minimized(pid, false);
    ax_raise(pid);
    let _ = app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    let until = Instant::now() + ACTIVATE_WAIT;
    while Instant::now() < until {
        if process::foreground_pid() == Some(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    process::foreground_pid() == Some(pid)
}

pub fn hide(wid: u32) {
    let Some(pid) = pid_of_window(wid) else { return };
    if !ax_set_minimized(pid, true)
        && let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32)
    {
        let _ = app.hide();
    }
}

pub fn unhide(pid: u32, _wid: u32) {
    let _ = ax_set_minimized(pid, false);
    if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
        let _ = app.unhide();
    }
}

pub fn show(pid: u32, what: Show) -> Result<()> {
    let (wid, _) = process::main_window(pid).ok_or_else(|| AppError::Invalid(tr!("That client has no window yet.")))?;
    match what {
        Show::Minimize => hide(wid),
        Show::Restore => unhide(pid, wid),
        Show::Focus => {
            unhide(pid, wid);
            if !activate_pid(pid) {
                return Err(AppError::Invalid(tr!("macOS didn't let RoALT bring that client to the front.")));
            }
        }
    }
    Ok(())
}

fn cannot_move() -> AppError {
    AppError::Invalid(if crate::platform::accessibility_granted() {
        tr!("macOS didn't let RoALT move that Roblox window.")
    } else {
        tr!("RoALT can't move Roblox windows yet. Allow RoALT in System Settings › Privacy & Security › Accessibility.")
    })
}

static SAVED: Mutex<Vec<(String, u32, Rect)>> = Mutex::new(Vec::new());

fn saved() -> MutexGuard<'static, Vec<(String, u32, Rect)>> {
    SAVED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn micro(id: &str, pid: u32, on: bool, size: (u32, u32)) -> Result<(u32, u32)> {
    let (wid, _) = process::main_window(pid).ok_or_else(|| AppError::Invalid(tr!("That client has no window yet.")))?;
    if on {
        if !saved().iter().any(|(i, p, _)| i == id && *p == pid)
            && let Some(r) = ax_get_frame(pid).or_else(|| window_bounds(wid))
        {
            saved().push((id.to_owned(), pid, r));
        }
        unhide(pid, wid);
        if !ax_set_frame(pid, (0, 0, size.0 as i32, size.1 as i32 + MAC_TITLEBAR_H), true) {
            saved().retain(|(i, p, _)| !(i == id && *p == pid));
            return Err(cannot_move());
        }
    } else {
        let prev = {
            let mut s = saved();
            let at = s.iter().position(|(i, p, ..)| i == id && *p == pid);
            at.map(|i| s.remove(i).2)
        };
        unhide(pid, wid);
        if let Some(r) = prev {
            let _ = ax_set_frame(pid, r, false);
        } else {
            let _ = ax_set_frame(pid, (0, 0, 1280, 720 + MAC_TITLEBAR_H), true);
        }
    }
    let bounds = ax_get_frame(pid)
        .or_else(|| window_bounds(wid))
        .ok_or_else(|| AppError::Invalid(tr!("That client's window has closed.")))?;
    Ok((bounds.2.max(1) as u32, (bounds.3 - MAC_TITLEBAR_H).max(1) as u32))
}

pub fn place(id: &str, pid: u32, rect: Rect, small: Small) -> Result<()> {
    let (wid, _) = process::main_window(pid).ok_or_else(|| AppError::Invalid(tr!("That client has no window yet.")))?;
    if small.is_some() {
        if !saved().iter().any(|(i, p, _)| i == id && *p == pid)
            && let Some(r) = ax_get_frame(pid).or_else(|| window_bounds(wid))
        {
            saved().push((id.to_owned(), pid, r));
        }
    } else {
        saved().retain(|(i, p, _)| !(i == id && *p == pid));
    }
    unhide(pid, wid);
    if ax_set_frame(pid, rect, false) {
        Ok(())
    } else {
        Err(cannot_move())
    }
}

pub fn tile(clients: &[(String, u32)], area: Rect, micro: Option<(u32, u32)>) -> Vec<(String, Option<Small>)> {
    let wins: Vec<(&str, u32)> = clients
        .iter()
        .filter_map(|(id, pid)| match process::main_window(*pid) {
            Some((_, false)) => Some((id.as_str(), *pid)),
            _ => None,
        })
        .collect();
    let fr = default_frame();
    let cell = micro.map(|(w, h)| (w as i32 + fr.0, h as i32 + fr.1));
    let cells = grid(wins.len(), area, cell);
    let mut out = Vec::new();
    for (&(id, pid), &rect) in wins.iter().zip(&cells) {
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

pub fn frame_of(_pid: u32) -> Option<(i32, i32)> {
    Some((0, MAC_TITLEBAR_H))
}

pub fn default_frame() -> (i32, i32) {
    (0, MAC_TITLEBAR_H)
}

pub fn sweep(_clients: &[(u32, Option<(u32, u32)>)]) {}

pub fn recover() {}

pub fn retitled() -> bool {
    false
}

pub fn retitle(_want: &[(u32, Option<String>)]) {}
