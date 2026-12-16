//! Linux process enumeration, lifecycle, and window-PID helpers via `/proc`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::{ProcInfo, UNREAD_START};
use crate::error::{AppError, Result};

const CLIENT_EXES: [&str; 4] = ["cordial-run", "cordial", "sober", "RobloxPlayerBeta.exe"];
const INSTALLER_EXES: [&str; 2] = ["RobloxPlayerInstaller.exe", "flatpak"];

fn clk_tck() -> u64 {
    static TCK: OnceLock<u64> = OnceLock::new();
    *TCK.get_or_init(|| {
        // SAFETY: queries POSIX clock ticks per second.
        let v = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if v > 0 { v as u64 } else { 100 }
    })
}

fn boot_time_secs() -> u64 {
    static BTIME: OnceLock<u64> = OnceLock::new();
    *BTIME.get_or_init(|| {
        std::fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse::<u64>().ok())
            })
            .unwrap_or(0)
    })
}

fn list_pids() -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .collect()
}

struct StatInfo {
    state: char,
    ppid: u32,
    start_ticks: u64,
}

fn parse_stat(pid: u32) -> Option<StatInfo> {
    let raw = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = raw.rsplit_once(')')?;
    let mut parts = after.split_whitespace();
    let state = parts.next()?.chars().next()?;
    let ppid = parts.next()?.parse::<u32>().ok()?;
    // Fields after `)`: 0=state, 1=ppid, ..., 19=starttime (field 22 overall).
    let start_ticks = parts.nth(17)?.parse::<u64>().ok()?;
    Some(StatInfo { state, ppid, start_ticks })
}

pub fn exe_path(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

pub fn exe_name(pid: u32) -> Option<String> {
    if let Some(p) = exe_path(pid)
        && let Some(n) = p.file_name()
    {
        let s = n.to_string_lossy();
        let trimmed = s.strip_suffix(" (deleted)").unwrap_or(&s);
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    comm(pid)
}

fn comm(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

pub fn start_time(pid: u32) -> Option<u64> {
    let st = parse_stat(pid)?;
    if matches!(st.state, 'Z' | 'X') {
        return None;
    }
    Some(boot_time_secs().saturating_add(st.start_ticks / clk_tck()))
}

fn is_client_proc(pid: u32) -> bool {
    let Some(name) = exe_name(pid) else { return false };
    let low = name.to_ascii_lowercase();
    if CLIENT_EXES.iter().any(|c| low.eq_ignore_ascii_case(c)) {
        // Avoid matching the `cordial` CLI help probe or flatpak wrapper that isn't a running game.
        if low == "cordial" {
            return std::fs::read(format!("/proc/{pid}/cmdline"))
                .ok()
                .is_none_or(|b| !String::from_utf8_lossy(&b).contains("--help"));
        }
        return true;
    }
    false
}

pub fn roblox_processes() -> Vec<ProcInfo> {
    clients(None)
}

pub fn client_under(launcher: u32) -> Option<ProcInfo> {
    clients(Some(launcher)).into_iter().max_by_key(|p| p.start_time)
}

type Parents = HashMap<u32, u32>;

fn above(parents: &Parents, pid: u32) -> impl Iterator<Item = u32> {
    std::iter::successors(parents.get(&pid).copied(), |p| parents.get(p).copied()).take(parents.len())
}

// Sober stays open as the parent of its helpers and of the process that runs the game, which calls itself "Main".
fn clients(under: Option<u32>) -> Vec<ProcInfo> {
    let parents: Parents = list_pids().into_iter().filter_map(|pid| Some((pid, parse_stat(pid)?.ppid))).collect();
    let (direct, launchers): (HashSet<u32>, HashSet<u32>) =
        parents.keys().copied().filter(|&pid| is_client_proc(pid)).partition(|&pid| exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case("cordial-run")));
    let engines = parents.keys().copied().filter(|&pid| {
        direct.contains(&pid) || (above(&parents, pid).any(|p| launchers.contains(&p)) && comm(pid).is_some_and(|c| c == "Main"))
    });
    let engines = engines.collect();
    games(&parents, &launchers, &engines, under).into_iter().filter_map(|pid| Some(ProcInfo { pid, start_time: start_time(pid)? })).collect()
}

fn games(parents: &Parents, launchers: &HashSet<u32>, engines: &HashSet<u32>, under: Option<u32>) -> Vec<u32> {
    let outermost = |set: &HashSet<u32>| -> Vec<u32> { set.iter().copied().filter(|&pid| !above(parents, pid).any(|p| set.contains(&p))).collect() };
    let mut games = outermost(engines);
    let started: HashSet<u32> = games.iter().flat_map(|&pid| above(parents, pid)).collect();
    games.extend(outermost(launchers).into_iter().filter(|pid| !started.contains(pid)));
    games.retain(|&pid| under.is_none_or(|root| above(parents, pid).any(|p| p == root)));
    games
}

pub fn roblox_and_studio_pids() -> Option<HashSet<u32>> {
    let mut out = HashSet::new();
    for pid in list_pids() {
        if is_client_proc(pid)
            || exe_name(pid).is_some_and(|n| n.eq_ignore_ascii_case("RobloxStudioBeta.exe") || n.eq_ignore_ascii_case("RobloxStudio"))
        {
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
    exe.eq_ignore_ascii_case("sober_services") || exe.eq_ignore_ascii_case("bwrap")
}

pub fn installer_running() -> bool {
    list_pids().into_iter().any(|pid| {
        let Some(name) = exe_name(pid) else { return false };
        if name.eq_ignore_ascii_case(INSTALLER_EXES[0]) {
            return true;
        }
        if name.eq_ignore_ascii_case(INSTALLER_EXES[1]) {
            return std::fs::read(format!("/proc/{pid}/cmdline"))
                .ok()
                .is_some_and(|b| {
                    let s = String::from_utf8_lossy(&b);
                    (s.contains("update") || s.contains("install")) && (s.contains("Sober") || s.contains("Cordial"))
                });
        }
        false
    })
}

pub fn idle_tray_copies() -> Vec<ProcInfo> {
    Vec::new()
}

pub fn descendants(root: u32) -> Vec<ProcInfo> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for pid in list_pids() {
        if let Some(st) = parse_stat(pid)
            && !matches!(st.state, 'Z' | 'X')
        {
            children.entry(st.ppid).or_default().push(pid);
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

// Sober would report a crash if only the game below it ended.
fn launcher_of(pid: u32) -> u32 {
    std::iter::successors(parse_stat(pid).map(|s| s.ppid), |&p| parse_stat(p).map(|s| s.ppid)).filter(|&p| is_client_proc(p)).last().unwrap_or(pid)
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
    let launcher = launcher_of(pid);
    let kids: Vec<u32> = descendants(launcher).into_iter().map(|p| p.pid).chain([launcher]).filter(|&p| p != pid).collect();
    if !force {
        // SAFETY: sends SIGTERM to target PID verified above (and its children).
        unsafe {
            let _ = libc::kill(pid as i32, libc::SIGTERM);
            for &kid in &kids {
                let _ = libc::kill(kid as i32, libc::SIGTERM);
            }
        }
        let deadline = Instant::now() + grace;
        while Instant::now() < deadline {
            if !same() {
                crate::launcher::client::cleanup_profile_secrets();
                return Ok(());
            }
            sleep(Duration::from_millis(100));
        }
    }
    if !same() {
        crate::launcher::client::cleanup_profile_secrets();
        return Ok(());
    }
    // SAFETY: sends SIGKILL after verifying PID identity.
    unsafe {
        for &kid in &kids {
            let _ = libc::kill(kid as i32, libc::SIGKILL);
        }
        if libc::kill(pid as i32, libc::SIGKILL) != 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() != Some(libc::ESRCH) {
                return Err(AppError::Internal(tr!("Could not close Roblox (process {pid}): {why}", pid = pid, why = e)));
            }
        }
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline && same() {
        sleep(Duration::from_millis(50));
    }
    crate::launcher::client::cleanup_profile_secrets();
    Ok(())
}

pub fn hung(_pid: u32) -> bool {
    false
}

pub fn foreground_pid() -> Option<u32> {
    crate::instances::window::linux_foreground_pid()
}

pub fn main_window(pid: u32) -> Option<(u32, bool)> {
    crate::instances::window::linux_main_window(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_is_the_game_process_or_else_its_launcher() {
        let (bwrap, sober, helper, game, below_game) = (10, 11, 12, 13, 14);
        let (other_bwrap, other_sober, other_helper) = (20, 21, 22);
        let parents = HashMap::from([
            (bwrap, 1),
            (sober, bwrap),
            (helper, sober),
            (game, sober),
            (below_game, game),
            (other_bwrap, 1),
            (other_sober, other_bwrap),
            (other_helper, other_sober),
        ]);
        let launchers = HashSet::from([sober, helper, other_sober, other_helper]);
        let find = |engines: &[u32], under| {
            let mut found = games(&parents, &launchers, &engines.iter().copied().collect(), under);
            found.sort();
            found
        };
        assert_eq!(find(&[], None), [sober, other_sober], "still starting");
        assert_eq!(find(&[game, below_game], None), [game, other_sober]);
        assert_eq!(find(&[game], Some(bwrap)), [game]);
        assert_eq!(find(&[game], Some(sober)), [game]);
        assert_eq!(find(&[], Some(sober)), [0u32; 0]);
        assert_eq!(find(&[game], Some(game)), [0u32; 0]);
    }

    #[test]
    fn reads_own_process_info() {
        let me = std::process::id();
        assert!(start_time(me).is_some_and(|t| t > 1_500_000_000));
        assert!(exe_path(me).is_some());
        assert!(!hung(me));
    }
}
