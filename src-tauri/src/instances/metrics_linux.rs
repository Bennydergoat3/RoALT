//! Linux system & per-process metrics via `/proc`.
//! Uses `sysconf(_SC_PAGESIZE)` and `sysconf(_SC_CLK_TCK)` and sums PSS/CPU/IO across descendants.

use std::sync::OnceLock;

use super::{Pressure, Reading};
use crate::instances::process;

fn page_size() -> u64 {
    static PAGE: OnceLock<u64> = OnceLock::new();
    *PAGE.get_or_init(|| {
        // SAFETY: reads OS page size.
        let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if p > 0 { p as u64 } else { 4096 }
    })
}

fn clk_tck() -> u64 {
    static TCK: OnceLock<u64> = OnceLock::new();
    *TCK.get_or_init(|| {
        // SAFETY: reads POSIX clock ticks per second.
        let v = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if v > 0 { v as u64 } else { 100 }
    })
}

pub(super) fn cpu_times() -> Option<(u64, u64)> {
    let raw = std::fs::read_to_string("/proc/stat").ok()?;
    let line = raw.lines().find(|l| l.starts_with("cpu "))?;
    let vals: Vec<u64> = line.split_whitespace().skip(1).filter_map(|s| s.parse().ok()).collect();
    if vals.len() < 4 {
        return None;
    }
    let idle = vals[3].saturating_add(vals.get(4).copied().unwrap_or(0));
    let total: u64 = vals.iter().copied().sum();
    Some((idle, total))
}

fn parse_meminfo_kb(key: &str, text: &str) -> Option<u64> {
    text.lines().find_map(|l| {
        let rest = l.strip_prefix(key)?;
        rest.split_whitespace().next()?.parse::<u64>().ok()
    })
}

pub(crate) fn memory() -> Option<(u64, u64)> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let total = parse_meminfo_kb("MemTotal:", &text)?.saturating_mul(1024);
    let avail = parse_meminfo_kb("MemAvailable:", &text)
        .or_else(|| parse_meminfo_kb("MemFree:", &text))?
        .saturating_mul(1024);
    let used = total.saturating_sub(avail);
    Some((used, total))
}

pub(crate) fn pressure() -> Option<Pressure> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let total = parse_meminfo_kb("MemTotal:", &text)?.saturating_mul(1024);
    let avail = parse_meminfo_kb("MemAvailable:", &text)
        .or_else(|| parse_meminfo_kb("MemFree:", &text))?
        .saturating_mul(1024);
    let swap_total = parse_meminfo_kb("SwapTotal:", &text).unwrap_or(0).saturating_mul(1024);
    let swap_free = parse_meminfo_kb("SwapFree:", &text).unwrap_or(0).saturating_mul(1024);
    let swap_used = swap_total.saturating_sub(swap_free);
    let commit = parse_meminfo_kb("Committed_AS:", &text)
        .map(|k| k.saturating_mul(1024))
        .unwrap_or_else(|| total.saturating_sub(avail).saturating_add(swap_used));
    let limit = parse_meminfo_kb("CommitLimit:", &text)
        .map(|k| k.saturating_mul(1024))
        .filter(|&v| v > 0)
        .unwrap_or_else(|| total.saturating_add(swap_total))
        .max(commit);
    Some(Pressure {
        commit_mb: commit >> 20,
        limit_mb: limit >> 20,
        avail_mb: avail >> 20,
    })
}

fn read_single(pid: u32) -> Option<Reading> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let (_, after) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = after.split_whitespace().collect();
    // After `)`: index 11 = utime, index 12 = stime (fields 14 & 15 overall).
    let utime = fields.get(11)?.parse::<u64>().ok()?;
    let stime = fields.get(12)?.parse::<u64>().ok()?;
    let ticks = utime.saturating_add(stime);
    // `Sampler` expects 100 ns ticks (10_000_000 per core-second).
    let cpu = (u128::from(ticks).saturating_mul(10_000_000) / u128::from(clk_tck())) as u64;

    let rss_bytes = std::fs::read_to_string(format!("/proc/{pid}/statm"))
        .ok()
        .and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages.saturating_mul(page_size()))
        .unwrap_or(0);

    let pss_bytes = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
        .ok()
        .and_then(|s| parse_meminfo_kb("Pss:", &s))
        .map(|kb| kb.saturating_mul(1024));

    let private = pss_bytes.unwrap_or(rss_bytes);
    let mut read_bytes = 0u64;
    let mut write_bytes = 0u64;
    if let Ok(io) = std::fs::read_to_string(format!("/proc/{pid}/io")) {
        for line in io.lines() {
            if let Some(v) = line.strip_prefix("read_bytes:").and_then(|s| s.trim().parse::<u64>().ok()) {
                read_bytes = v;
            } else if let Some(v) = line.strip_prefix("write_bytes:").and_then(|s| s.trim().parse::<u64>().ok()) {
                write_bytes = v;
            }
        }
    }
    Some(Reading {
        cpu,
        memory: private,
        working_set: rss_bytes,
        private,
        read: read_bytes,
        write: write_bytes,
    })
}

pub fn read(pid: u32, t0: u64) -> Option<Reading> {
    if process::start_time(pid) != Some(t0) {
        return None;
    }
    let mut total = read_single(pid)?;
    for kid in process::descendants(pid) {
        if let Some(r) = read_single(kid.pid) {
            total.cpu = total.cpu.saturating_add(r.cpu);
            total.memory = total.memory.saturating_add(r.memory);
            total.working_set = total.working_set.saturating_add(r.working_set);
            total.private = total.private.saturating_add(r.private);
            total.read = total.read.saturating_add(r.read);
            total.write = total.write.saturating_add(r.write);
        }
    }
    Some(total)
}
