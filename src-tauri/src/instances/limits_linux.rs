//! Linux process scheduling limits:
//! - Thread-complete CPU core affinity via `sched_setaffinity` over every TID in `/proc/<pid>/task/*`
//! - Eco-mode I/O & CPU scheduling via `ioprio_set` (`IOPRIO_CLASS_IDLE` / `IOPRIO_CLASS_BE`) + best-effort `setpriority`
//! - CPU core & P/E class topology via `/sys/devices/system/cpu/cpu*/topology/` + `cpuinfo_max_freq`

use std::collections::HashSet;
use std::sync::OnceLock;

use super::{Job, Lp, Tier};
use crate::error::{AppError, Result};
use crate::instances::process;

const IOPRIO_WHO_PROCESS: libc::c_int = 1;
const IOPRIO_CLASS_BE: u32 = 2;
const IOPRIO_CLASS_IDLE: u32 = 3;

fn ioprio_value(class: u32, data: u32) -> libc::c_int {
    ((class << 13) | (data & 0x1fff)) as libc::c_int
}

fn verify_client(pid: u32, t0: u64) -> Result<()> {
    if process::start_time(pid) != Some(t0) {
        return Err(AppError::Invalid(tr!("That client has closed.")));
    }
    Ok(())
}

fn tree_pids(pid: u32) -> Vec<u32> {
    let mut pids = vec![pid];
    pids.extend(process::descendants(pid).into_iter().map(|p| p.pid));
    pids
}

fn all_tids(pid: u32) -> Vec<libc::pid_t> {
    let mut tids = Vec::new();
    for p in tree_pids(pid) {
        if let Ok(entries) = std::fs::read_dir(format!("/proc/{p}/task")) {
            let mut found = false;
            for e in entries.flatten() {
                if let Some(tid) = e.file_name().to_str().and_then(|s| s.parse::<libc::pid_t>().ok()) {
                    tids.push(tid);
                    found = true;
                }
            }
            if !found {
                tids.push(p as libc::pid_t);
            }
        } else {
            tids.push(p as libc::pid_t);
        }
    }
    tids
}

fn system_affinity_mask() -> u64 {
    let n = std::thread::available_parallelism().map_or(1, |v| v.get()).min(64);
    if n == 64 { u64::MAX } else { (1u64 << n) - 1 }
}

pub(crate) fn set_cap(_job: &Job, _cap: Option<u8>) -> Result<()> {
    Ok(())
}

pub(super) fn assign_job(pid: u32, t0: u64, cap: Option<u8>) -> Result<Job> {
    verify_client(pid, t0)?;
    let job = Job;
    set_cap(&job, cap)?;
    Ok(job)
}

pub fn trim(pid: u32, t0: u64) -> Result<()> {
    verify_client(pid, t0)
}

pub(super) fn set_affinity(pid: u32, t0: u64, mask: Option<u64>) -> Result<()> {
    verify_client(pid, t0)?;
    let system = system_affinity_mask();
    let effective = match mask {
        Some(m) => super::clamp_affinity(m, system).ok_or_else(|| AppError::Invalid(tr!("None of those CPU cores exist here.")))?,
        None => system,
    };
    // SAFETY: zero-initializing `libc::cpu_set_t` and setting bits < CPU_SETSIZE is safe.
    let mut set: libc::cpu_set_t = unsafe { std::mem::zeroed() };
    for bit in 0..64usize {
        if (effective >> bit) & 1 == 1 {
            // SAFETY: `bit < 64 <= CPU_SETSIZE (1024)`.
            unsafe { libc::CPU_SET(bit, &mut set) };
        }
    }
    let mut any_ok = false;
    for tid in all_tids(pid) {
        // SAFETY: `set` is a valid `cpu_set_t` of exact `size_of::<libc::cpu_set_t>()`.
        if unsafe { libc::sched_setaffinity(tid, size_of::<libc::cpu_set_t>(), &set) } == 0 {
            any_ok = true;
        }
    }
    if !any_ok {
        log::debug!("process {pid}: sched_setaffinity could not be applied to any thread");
    }
    Ok(())
}

pub(super) fn set_tier(pid: u32, t0: u64, tier: Tier) -> Result<()> {
    verify_client(pid, t0)?;
    let (nice, ioprio) = match tier {
        Tier::Eco => (10, ioprio_value(IOPRIO_CLASS_IDLE, 0)),
        Tier::Normal => (0, ioprio_value(IOPRIO_CLASS_BE, 4)),
        Tier::Boost => (-4, ioprio_value(IOPRIO_CLASS_BE, 1)),
    };
    for tid in all_tids(pid) {
        // SAFETY: standard Linux `ioprio_set` and `setpriority` syscalls.
        // Note: raising nice on Linux is always allowed; lowering nice back requires CAP_SYS_NICE/RLIMIT_NICE,
        // while `ioprio_set` BE/IDLE can be toggled freely by unprivileged users on Linux 5.x+.
        unsafe {
            let _ = libc::syscall(libc::SYS_ioprio_set, IOPRIO_WHO_PROCESS, tid, ioprio);
            let _ = libc::setpriority(libc::PRIO_PROCESS, tid as libc::id_t, nice);
        }
    }
    Ok(())
}

pub fn reset_followed(pid: u32, t0: u64) -> bool {
    let _ = set_affinity(pid, t0, None);
    let _ = set_tier(pid, t0, Tier::Normal);
    false
}

pub(super) fn topology() -> &'static Option<Vec<Lp>> {
    static TOPOLOGY: OnceLock<Option<Vec<Lp>>> = OnceLock::new();
    TOPOLOGY.get_or_init(|| {
        let mut entries = Vec::new();
        let mut freqs = Vec::new();
        for idx in 0..64u32 {
            let base = format!("/sys/devices/system/cpu/cpu{idx}");
            if !std::path::Path::new(&base).is_dir() {
                continue;
            }
            let online = std::fs::read_to_string(format!("{base}/online")).ok().is_none_or(|s| s.trim() != "0");
            if !online {
                continue;
            }
            let core = std::fs::read_to_string(format!("{base}/topology/core_id"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .unwrap_or(idx as u8);
            let pkg = std::fs::read_to_string(format!("{base}/topology/physical_package_id"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .unwrap_or(0);
            let freq = std::fs::read_to_string(format!("{base}/cpufreq/cpuinfo_max_freq"))
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let l3 = std::fs::read_to_string(format!("{base}/cache/index3/size"))
                .ok()
                .and_then(|s| s.trim().strip_suffix('K')?.parse::<u32>().ok())
                .map(|kb| kb * 1024)
                .unwrap_or(0);
            freqs.push(freq);
            entries.push((idx, core, pkg, freq, l3));
        }
        if entries.is_empty() {
            return None;
        }
        let max_freq = freqs.iter().copied().max().unwrap_or(0);
        let distinct_freqs: HashSet<u64> = freqs.iter().copied().filter(|&f| f > 0).collect();
        let hybrid = distinct_freqs.len() > 1 && max_freq > 0;
        let lps: Vec<Lp> = entries
            .into_iter()
            .map(|(index, core, llc, freq, l3)| {
                let class = if hybrid && freq > 0 && freq * 100 >= max_freq * 90 { 1 } else { 0 };
                Lp { index, core, class, llc, l3 }
            })
            .collect();
        Some(lps)
    })
}
