//! Linux window discovery, focus, tiling, minimize/restore, and retitling.
//!
//! Backends (auto-detected):
//! 1. Hyprland (`HYPRLAND_INSTANCE_SIGNATURE` via `hyprctl`)
//! 2. Sway (`SWAYSOCK` via `swaymsg`)
//! 3. X11 (`DISPLAY` via pure-Rust `x11rb` EWMH — zero external `wmctrl`/`xdotool` required)
//!
//! Note: Minimize uses real WM minimize/scratchpad (never kills or disconnects a running client).

use std::collections::{HashMap, HashSet};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use x11rb::connection::Connection;
use x11rb::protocol::res;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt, EventMask, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{Rect, Show, Small, grid};
use crate::error::{AppError, Result};
use crate::instances::process;
use crate::platform::host_command;

const DEFAULT_FRAME: (i32, i32) = (0, 32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Backend {
    Hyprland,
    Sway,
    X11,
    None,
}

fn backend() -> Backend {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some_and(|v| !v.is_empty()) {
        Backend::Hyprland
    } else if std::env::var_os("SWAYSOCK").is_some_and(|v| !v.is_empty()) {
        Backend::Sway
    } else if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
        Backend::X11
    } else {
        Backend::None
    }
}

pub(crate) fn can_enumerate() -> bool {
    backend() != Backend::None
}

static RETITLED: AtomicBool = AtomicBool::new(false);
static WID_TO_PID: OnceLock<Mutex<HashMap<u32, u32>>> = OnceLock::new();

fn wid_map() -> &'static Mutex<HashMap<u32, u32>> {
    WID_TO_PID.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn pid_for_wid(wid: u32) -> Option<u32> {
    wid_map().lock().unwrap_or_else(|e| e.into_inner()).get(&wid).copied()
}

fn record_wid(wid: u32, pid: u32) {
    wid_map().lock().unwrap_or_else(|e| e.into_inner()).insert(wid, pid);
}

fn pid_tree(pid: u32) -> HashSet<u32> {
    let mut set = HashSet::from([pid]);
    for kid in process::descendants(pid) {
        set.insert(kid.pid);
    }
    set
}

fn x11_conn() -> Option<(RustConnection, usize)> {
    RustConnection::connect(None).ok()
}

fn x11_atom(conn: &RustConnection, name: &[u8]) -> Option<u32> {
    conn.intern_atom(false, name).ok()?.reply().ok().map(|r| r.atom)
}

fn x11_get_u32_prop(conn: &RustConnection, win: Window, atom: u32) -> Option<u32> {
    let reply = conn.get_property(false, win, atom, AtomEnum::ANY, 0, 1).ok()?.reply().ok()?;
    reply.value32()?.next()
}

fn x11_get_u32_list(conn: &RustConnection, win: Window, atom: u32) -> Vec<u32> {
    let Ok(cookie) = conn.get_property(false, win, atom, AtomEnum::ANY, 0, 4096) else {
        return Vec::new();
    };
    let Ok(reply) = cookie.reply() else { return Vec::new() };
    reply.value32().map(|it| it.collect()).unwrap_or_default()
}

fn x11_send_client_msg(conn: &RustConnection, root: Window, target: Window, msg_type: u32, data: [u32; 5]) {
    let ev = ClientMessageEvent::new(32, target, msg_type, data);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    let _ = conn.send_event(false, root, mask, ev);
    let _ = conn.flush();
}

// _NET_WM_PID is the number a sandboxed client sees for itself; the X server knows the real one.
fn x11_window_pid(conn: &RustConnection, win: Window) -> Option<u32> {
    let spec = res::ClientIdSpec { client: win, mask: res::ClientIdMask::LOCAL_CLIENT_PID };
    let ids = res::query_client_ids(conn, &[spec]).ok().and_then(|c| c.reply().ok());
    match ids {
        Some(r) => r.ids.iter().find(|i| i.spec.mask.contains(res::ClientIdMask::LOCAL_CLIENT_PID))?.value.first().copied(),
        None => x11_get_u32_prop(conn, win, x11_atom(conn, b"_NET_WM_PID")?),
    }
}

fn x11_main_window(pid: u32) -> Option<(u32, bool)> {
    let (conn, screen_num) = x11_conn()?;
    let root = conn.setup().roots[screen_num].root;
    let client_list = x11_atom(&conn, b"_NET_CLIENT_LIST")?;
    let wm_state = x11_atom(&conn, b"_NET_WM_STATE")?;
    let state_hidden = x11_atom(&conn, b"_NET_WM_STATE_HIDDEN")?;
    let tree = pid_tree(pid);
    for wid in x11_get_u32_list(&conn, root, client_list) {
        if x11_window_pid(&conn, wid).is_some_and(|p| tree.contains(&p)) {
            let hidden = x11_get_u32_list(&conn, wid, wm_state).contains(&state_hidden);
            record_wid(wid, pid);
            return Some((wid, hidden));
        }
    }
    None
}

fn x11_foreground_pid() -> Option<u32> {
    let (conn, screen_num) = x11_conn()?;
    let root = conn.setup().roots[screen_num].root;
    let active = x11_atom(&conn, b"_NET_ACTIVE_WINDOW")?;
    let wid = x11_get_u32_prop(&conn, root, active)?;
    if wid == 0 {
        return None;
    }
    pid_for_wid(wid).or_else(|| x11_window_pid(&conn, wid))
}

fn hypr_json(args: &[&str]) -> Option<serde_json::Value> {
    let out = host_command("hyprctl")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten()
}

fn hypr_dispatch(cmd: &str, arg: &str) -> bool {
    host_command("hyprctl")
        .args(["dispatch", cmd, arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn hypr_main_window(pid: u32) -> Option<(u32, bool)> {
    let clients = hypr_json(&["-j", "clients"])?;
    let tree = pid_tree(pid);
    for c in clients.as_array()? {
        let cpid = c.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        if !tree.contains(&cpid) {
            continue;
        }
        let hidden = c.get("workspace").and_then(|w| w.get("name")).and_then(|n| n.as_str()).is_some_and(|n| n.starts_with("special:"))
            || c.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
        let wid = c
            .get("address")
            .and_then(|v| v.as_str())
            .and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
            .map(|a| (a & 0xffff_ffff) as u32)
            .filter(|&w| w != 0)
            .unwrap_or(cpid);
        record_wid(wid, pid);
        return Some((wid, hidden));
    }
    None
}

fn sway_tree() -> Option<serde_json::Value> {
    let out = host_command("swaymsg")
        .args(["-t", "get_tree"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| serde_json::from_slice(&out.stdout).ok()).flatten()
}

fn sway_find_node<'a>(node: &'a serde_json::Value, tree: &HashSet<u32>, in_scratch: bool) -> Option<(u32, bool, &'a serde_json::Value)> {
    let scratch = in_scratch || node.get("name").and_then(|v| v.as_str()) == Some("__i3_scratch");
    if let Some(pid) = node.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32)
        && tree.contains(&pid)
    {
        let wid = node.get("id").and_then(|v| v.as_u64()).unwrap_or(u64::from(pid)) as u32;
        return Some((wid, scratch, node));
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
            for child in arr {
                if let Some(found) = sway_find_node(child, tree, scratch) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn sway_find_focused_pid(node: &serde_json::Value) -> Option<u32> {
    if node.get("focused").and_then(|v| v.as_bool()) == Some(true)
        && let Some(pid) = node.get("pid").and_then(|v| v.as_u64())
    {
        return Some(pid as u32);
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
            for child in arr {
                if let Some(p) = sway_find_focused_pid(child) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn sway_cmd(cmd: &str) -> bool {
    host_command("swaymsg")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(crate) fn linux_main_window(pid: u32) -> Option<(u32, bool)> {
    let found = match backend() {
        Backend::Hyprland => hypr_main_window(pid).or_else(|| x11_main_window(pid)),
        Backend::Sway => sway_tree()
            .and_then(|root| {
                sway_find_node(&root, &pid_tree(pid), false).map(|(w, h, _)| {
                    record_wid(w, pid);
                    (w, h)
                })
            })
            .or_else(|| x11_main_window(pid)),
        Backend::X11 => x11_main_window(pid),
        Backend::None => None,
    };
    if found.is_some() {
        return found;
    }
    // On pure Wayland compositors without window enumeration (GNOME/KDE), Cordial's devctl socket
    // still lets RoALT take live previews and send input using PID as a synthetic handle.
    if crate::launcher::client::devctl_socket_for_pid(pid).is_some() {
        record_wid(pid, pid);
        return Some((pid, false));
    }
    None
}

pub(crate) fn linux_foreground_pid() -> Option<u32> {
    match backend() {
        Backend::Hyprland => hypr_json(&["-j", "activewindow"])
            .and_then(|v| v.get("pid")?.as_u64())
            .filter(|&p| p > 0)
            .map(|p| p as u32)
            .or_else(x11_foreground_pid),
        Backend::Sway => sway_tree().and_then(|t| sway_find_focused_pid(&t)).or_else(x11_foreground_pid),
        Backend::X11 => x11_foreground_pid(),
        Backend::None => None,
    }
}

pub(crate) fn window_bounds(wid: u32) -> Option<Rect> {
    let (conn, screen_num) = x11_conn()?;
    let root = conn.setup().roots[screen_num].root;
    let geom = conn.get_geometry(wid).ok()?.reply().ok()?;
    let trans = conn.translate_coordinates(wid, root, 0, 0).ok()?.reply().ok()?;
    Some((i32::from(trans.dst_x), i32::from(trans.dst_y), i32::from(geom.width), i32::from(geom.height)))
}

pub fn activate_pid(pid: u32) -> bool {
    match backend() {
        Backend::Hyprland => hypr_dispatch("focuswindow", &format!("pid:{pid}")),
        Backend::Sway => sway_cmd(&format!("[pid={pid}] focus")),
        Backend::X11 => {
            let Some((wid, _)) = x11_main_window(pid) else { return false };
            let Some((conn, screen_num)) = x11_conn() else { return false };
            let root = conn.setup().roots[screen_num].root;
            let _ = conn.map_window(wid);
            if let Some(active) = x11_atom(&conn, b"_NET_ACTIVE_WINDOW") {
                x11_send_client_msg(&conn, root, wid, active, [2, 0, 0, 0, 0]);
            }
            let _ = conn.flush();
            true
        }
        Backend::None => false,
    }
}

pub fn hide(wid: u32) {
    if let Some(pid) = pid_for_wid(wid) {
        let _ = show(pid, Show::Minimize);
        return;
    }
    if let Some((conn, screen_num)) = x11_conn() {
        let root = conn.setup().roots[screen_num].root;
        if let Some(change_state) = x11_atom(&conn, b"WM_CHANGE_STATE") {
            x11_send_client_msg(&conn, root, wid, change_state, [3, 0, 0, 0, 0]);
        }
    }
}

pub fn unhide(pid: u32, _wid: u32) {
    let _ = show(pid, Show::Restore);
}

pub fn show(pid: u32, what: Show) -> Result<()> {
    match backend() {
        Backend::Hyprland => {
            let ok = match what {
                Show::Focus => {
                    let _ = hypr_dispatch("movetoworkspacesilent", &format!("+0,pid:{pid}"));
                    hypr_dispatch("focuswindow", &format!("pid:{pid}"))
                }
                Show::Minimize => hypr_dispatch("movetoworkspacesilent", &format!("special:roalt-hidden,pid:{pid}")),
                Show::Restore => hypr_dispatch("movetoworkspacesilent", &format!("+0,pid:{pid}")),
            };
            if ok {
                Ok(())
            } else {
                Err(AppError::Invalid("Could not control that Roblox window on Hyprland.".into()))
            }
        }
        Backend::Sway => {
            let ok = match what {
                Show::Focus => sway_cmd(&format!("[pid={pid}] focus")),
                Show::Minimize => sway_cmd(&format!("[pid={pid}] move scratchpad")),
                Show::Restore => sway_cmd(&format!("[pid={pid}] scratchpad show")),
            };
            if ok {
                Ok(())
            } else {
                Err(AppError::Invalid("Could not control that Roblox window on Sway.".into()))
            }
        }
        Backend::X11 => {
            let Some((wid, _)) = x11_main_window(pid) else {
                return Err(AppError::Invalid(tr!("That client has no window yet.")));
            };
            let Some((conn, screen_num)) = x11_conn() else {
                return Err(AppError::Invalid("Could not connect to the X11 display.".into()));
            };
            let root = conn.setup().roots[screen_num].root;
            match what {
                Show::Focus => {
                    let _ = conn.map_window(wid);
                    if let Some(active) = x11_atom(&conn, b"_NET_ACTIVE_WINDOW") {
                        x11_send_client_msg(&conn, root, wid, active, [2, 0, 0, 0, 0]);
                    }
                }
                Show::Minimize => {
                    if let Some(change_state) = x11_atom(&conn, b"WM_CHANGE_STATE") {
                        x11_send_client_msg(&conn, root, wid, change_state, [3, 0, 0, 0, 0]);
                    }
                }
                Show::Restore => {
                    let _ = conn.map_window(wid);
                    if let Some(active) = x11_atom(&conn, b"_NET_ACTIVE_WINDOW") {
                        x11_send_client_msg(&conn, root, wid, active, [2, 0, 0, 0, 0]);
                    }
                }
            }
            let _ = conn.flush();
            Ok(())
        }
        Backend::None => Err(AppError::Invalid("Window control on Linux requires X11, Hyprland, or Sway.".into())),
    }
}

pub fn micro(_id: &str, pid: u32, on: bool, size: (u32, u32)) -> Result<(u32, u32)> {
    let (w, h) = if on { (size.0.max(320), size.1.max(240)) } else { (1024, 720) };
    place("", pid, (40, 40, w as i32, h as i32), None)?;
    Ok((w, h))
}

pub fn place(_id: &str, pid: u32, rect: Rect, _small: Small) -> Result<()> {
    let (rx, ry, rw, rh) = rect;
    let (w, h) = (rw.max(200), rh.max(150));
    match backend() {
        Backend::Hyprland => {
            let _ = hypr_dispatch("setfloating", &format!("pid:{pid}"));
            let _ = hypr_dispatch("resizewindowpixel", &format!("exact {w} {h},pid:{pid}"));
            let _ = hypr_dispatch("movewindowpixel", &format!("exact {rx} {ry},pid:{pid}"));
            Ok(())
        }
        Backend::Sway => {
            if sway_cmd(&format!("[pid={pid}] floating enable, resize set {w} {h}, move position {rx} {ry}")) {
                Ok(())
            } else {
                Err(AppError::Invalid("Could not move that Roblox window on Sway.".into()))
            }
        }
        Backend::X11 => {
            let Some((wid, _)) = x11_main_window(pid) else {
                return Err(AppError::Invalid(tr!("That client has no window yet.")));
            };
            let Some((conn, screen_num)) = x11_conn() else {
                return Err(AppError::Invalid("Could not connect to the X11 display.".into()));
            };
            let root = conn.setup().roots[screen_num].root;
            if let (Some(wm_state), Some(max_v), Some(max_h)) = (
                x11_atom(&conn, b"_NET_WM_STATE"),
                x11_atom(&conn, b"_NET_WM_STATE_MAXIMIZED_VERT"),
                x11_atom(&conn, b"_NET_WM_STATE_MAXIMIZED_HORZ"),
            ) {
                x11_send_client_msg(&conn, root, wid, wm_state, [0, max_v, max_h, 2, 0]);
            }
            let _ = conn.map_window(wid);
            let aux = ConfigureWindowAux::new().x(rx).y(ry).width(w as u32).height(h as u32);
            let _ = conn.configure_window(wid, &aux);
            let _ = conn.flush();
            Ok(())
        }
        Backend::None => Err(AppError::Invalid("Window placement on Linux requires X11, Hyprland, or Sway.".into())),
    }
}

pub fn tile(clients: &[(String, u32)], area: Rect, micro_size: Option<(u32, u32)>) -> Vec<(String, Option<Small>)> {
    if clients.is_empty() {
        return Vec::new();
    }
    let slots = grid(clients.len(), area, micro_size.map(|(w, h)| (w as i32, h as i32)));
    clients
        .iter()
        .zip(slots)
        .map(|((id, pid), rect)| {
            let ok = place(id, *pid, rect, micro_size).is_ok();
            (id.clone(), ok.then_some(micro_size))
        })
        .collect()
}

pub fn frame_of(_pid: u32) -> Option<(i32, i32)> {
    Some(DEFAULT_FRAME)
}

pub fn default_frame() -> (i32, i32) {
    DEFAULT_FRAME
}

pub fn sweep(_clients: &[(u32, Option<(u32, u32)>)]) {}

pub fn recover() {}

pub fn retitled() -> bool {
    RETITLED.load(Ordering::Relaxed)
}

pub fn retitle(want: &[(u32, Option<String>)]) {
    if backend() != Backend::X11 {
        return;
    }
    let Some((conn, _)) = x11_conn() else { return };
    let Some(net_wm_name) = x11_atom(&conn, b"_NET_WM_NAME") else { return };
    let Some(utf8_string) = x11_atom(&conn, b"UTF8_STRING") else { return };
    let mut any = false;
    for (pid, title) in want {
        let Some(title) = title.as_deref() else { continue };
        let Some((wid, _)) = x11_main_window(*pid) else { continue };
        let _ = conn.change_property8(PropMode::REPLACE, wid, net_wm_name, utf8_string, title.as_bytes());
        let _ = conn.change_property8(PropMode::REPLACE, wid, AtomEnum::WM_NAME, AtomEnum::STRING, title.as_bytes());
        any = true;
    }
    if any {
        let _ = conn.flush();
        RETITLED.store(true, Ordering::Relaxed);
    }
}
