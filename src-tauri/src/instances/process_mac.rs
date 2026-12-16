//! macOS process enumeration, lifecycle, and window-PID helpers via `libproc` + AppKit.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use objc2_app_kit::{NSRunningApplication, NSWorkspace};

use super::{ProcInfo, UNREAD_START};
use crate::error::{AppError, Result};

const CLIENT_NAMES: [&str; 2] = ["RobloxPlayer", "Roblox"];
const STUDIO_NAME: &str = "RobloxStudio";
const INSTALLER_NAMES: [&str; 2] = ["RobloxPlayerInstaller", "RobloxInstaller"];
const SZOMB: u32 = 5;

fn list_pids() -> Vec<u32> {
    // SAFETY: queries PID count and fills our buffer via Darwin libproc.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
        if count <= 0 {
            return Vec::new();
        }
        let mut buf = vec![0i32; count as usize + 64];
        let got = libc::proc_listallpids(buf.as_mut_ptr().cast(), (buf.len() * size_of::<i32>()) as i32);
        if got <= 0 {
            return Vec::new();
        }
        buf.truncate(got as usize);
        buf.into_iter().filter(|&p| p > 0).map(|p| p as u32).collect()
    }
}

pub(super) fn bsd_info(pid: u32) -> Option<libc::proc_bsdinfo> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    // SAFETY: fills our stack `proc_bsdinfo` struct with exact byte size.
    let n = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size_of::<libc::proc_bsdinfo>() as i32,
        )
    };
    (n as usize == size_of::<libc::proc_bsdinfo>() && info.pbi_status != SZOMB).then_some(info)
}

pub fn exe_path(pid: u32) -> Option<PathBuf> {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: writes NUL-terminated UTF-8 path up to `buf.len()`.
    let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    let s = String::from_utf8_lossy(&buf).into_owned();
    (!s.is_empty()).then(|| PathBuf::from(s))
}

pub fn exe_name(pid: u32) -> Option<String> {
    exe_path(pid).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

pub fn start_time(pid: u32) -> Option<u64> {
    let info = bsd_info(pid)?;
    Some(info.pbi_start_tvsec)
}

fn is_client_name(name: &str) -> bool {
    CLIENT_NAMES.iter().any(|c| name.eq_ignore_ascii_case(c))
}

fn is_roblox_bundle(path: &Path) -> bool {
    let s = path.to_string_lossy().to_ascii_lowercase();
    s.contains("roblox.app/") || s.contains("robloxplayer.app/")
}

pub fn roblox_processes() -> Vec<ProcInfo> {
    list_pids()
        .into_iter()
        .filter_map(|pid| {
            let path = exe_path(pid)?;
            let name = path.file_name()?.to_string_lossy();
            if !is_client_name(&name) || !is_roblox_bundle(&path) {
                return None;
            }
            let t0 = start_time(pid).unwrap_or(UNREAD_START);
            Some(ProcInfo { pid, start_time: t0 })
        })
        .collect()
}

pub fn roblox_and_studio_pids() -> Option<HashSet<u32>> {
    let mut out = HashSet::new();
    for pid in list_pids() {
        let Some(path) = exe_path(pid) else { continue };
        let Some(name) = path.file_name().map(|n| n.to_string_lossy()) else { continue };
        if (is_client_name(&name) && is_roblox_bundle(&path)) || name.eq_ignore_ascii_case(STUDIO_NAME) {
            out.insert(pid);
        }
    }
    Some(out)
}

#[allow(dead_code)]
pub fn unreadable_roblox_pids() -> Vec<u32> {
    Vec::new()
}

#[allow(dead_code)]
pub fn is_roblox_helper(exe: &str) -> bool {
    exe.eq_ignore_ascii_case("RobloxCrashHandler") || exe.eq_ignore_ascii_case("RobloxPlayerInstaller")
}

pub fn installer_running() -> bool {
    list_pids().into_iter().any(|pid| {
        exe_name(pid).is_some_and(|n| INSTALLER_NAMES.iter().any(|i| n.eq_ignore_ascii_case(i)))
    })
}

pub fn idle_tray_copies() -> Vec<ProcInfo> {
    // macOS Roblox has no `--launch-to-tray` background helper process.
    Vec::new()
}

pub fn descendants(root: u32) -> Vec<ProcInfo> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for pid in list_pids() {
        if let Some(info) = bsd_info(pid) {
            children.entry(info.pbi_ppid).or_default().push(pid);
        }
    }
    let mut out = Vec::new();
    let mut stack = children.remove(&root).unwrap_or_default();
    let mut seen = HashSet::from([root]);
    while let Some(pid) = stack.pop() {
        if !seen.insert(pid) {
            continue;
        }
        if let Some(t0) = start_time(pid) {
            out.push(ProcInfo { pid, start_time: t0 });
        }
        if let Some(kids) = children.remove(&pid) {
            stack.extend(kids);
        }
    }
    out
}

pub fn unreadable_client(_pid: u32) -> bool {
    false
}

pub fn close(pid: u32, expected: Option<u64>, force: bool, grace: Duration) -> Result<()> {
    let same = || -> bool {
        match (start_time(pid), expected) {
            (None, _) => false,
            (Some(_), None | Some(UNREAD_START)) => true,
            (Some(actual), Some(want)) => actual == want,
        }
    };
    if !same() {
        return Ok(());
    }
    if !force {
        if let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid as i32) {
            let _ = app.terminate();
        } else {
            // SAFETY: sends SIGTERM to target PID verified above.
            let _ = unsafe { libc::kill(pid as i32, libc::SIGTERM) };
        }
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if !same() {
                return Ok(());
            }
            sleep(Duration::from_millis(100));
        }
    }
    if !same() {
        return Ok(());
    }
    // SAFETY: sends SIGKILL after verifying PID identity.
    if unsafe { libc::kill(pid as i32, libc::SIGKILL) } != 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::ESRCH) {
            return Err(AppError::Internal(tr!("Could not close Roblox (process {pid}): {why}", pid = pid, why = e)));
        }
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && same() {
        sleep(Duration::from_millis(50));
    }
    Ok(())
}

pub fn hung(_pid: u32) -> bool {
    false
}

pub fn foreground_pid() -> Option<u32> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let pid = app.processIdentifier();
    (pid > 0).then_some(pid as u32)
}

pub fn main_window(pid: u32) -> Option<(u32, bool)> {
    crate::instances::window::mac_main_window(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_own_process_info() {
        let me = std::process::id();
        assert!(start_time(me).is_some_and(|t| t > 1_500_000_000));
        assert!(exe_path(me).is_some());
        assert!(!hung(me));
    }

    #[test]
    fn lists_every_child_process() {
        let mut children: Vec<_> = (0..8).map(|_| std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap()).collect();
        let listed: HashSet<u32> = list_pids().into_iter().collect();
        let below: HashSet<u32> = descendants(std::process::id()).into_iter().map(|p| p.pid).collect();
        let pids: Vec<u32> = children.iter().map(std::process::Child::id).collect();
        for c in &mut children {
            c.kill().unwrap();
            c.wait().unwrap();
        }
        assert!(pids.iter().all(|p| listed.contains(p) && below.contains(p)), "{pids:?}");
        assert!(listed.contains(&std::process::id()));
    }
}
