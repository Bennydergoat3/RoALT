//! macOS system & per-process metrics via `proc_pid_rusage`, Mach `host_statistics{,64}`, and `sysctlbyname`.

use std::sync::OnceLock;

use super::{Pressure, Reading};
use crate::instances::process;

#[repr(C)]
struct MachTimebase {
    numer: u32,
    denom: u32,
}

unsafe extern "C" {
    fn mach_timebase_info(info: *mut MachTimebase) -> libc::c_int;
    fn mach_host_self() -> libc::mach_port_t;
}

fn timebase() -> (u64, u64) {
    static TB: OnceLock<(u64, u64)> = OnceLock::new();
    *TB.get_or_init(|| {
        let mut tb = MachTimebase { numer: 1, denom: 1 };
        // SAFETY: writes one local MachTimebase struct.
        if unsafe { mach_timebase_info(&raw mut tb) } == 0 && tb.denom > 0 {
            (u64::from(tb.numer), u64::from(tb.denom))
        } else {
            (1, 1)
        }
    })
}

fn sysctl_u64(name: &std::ffi::CStr) -> Option<u64> {
    let mut val: u64 = 0;
    let mut len = size_of::<u64>();
    // SAFETY: reads one u64 sysctl into a stack local.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&raw mut val).cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == size_of::<u64>()).then_some(val)
}

fn page_size() -> u64 {
    static PAGE: OnceLock<u64> = OnceLock::new();
    *PAGE.get_or_init(|| {
        // SAFETY: reads OS page size.
        let p = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if p > 0 { p as u64 } else { 4096 }
    })
}

pub(super) fn cpu_times() -> Option<(u64, u64)> {
    let mut info: libc::host_cpu_load_info = unsafe { std::mem::zeroed() };
    let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
    // SAFETY: queries Mach host CPU load ticks into a local struct.
    let rc = unsafe {
        libc::host_statistics(
            mach_host_self(),
            libc::HOST_CPU_LOAD_INFO,
            (&raw mut info).cast(),
            &raw mut count,
        )
    };
    if rc != 0 {
        return None;
    }
    let user = u64::from(info.cpu_ticks[libc::CPU_STATE_USER as usize]);
    let sys = u64::from(info.cpu_ticks[libc::CPU_STATE_SYSTEM as usize]);
    let idle = u64::from(info.cpu_ticks[libc::CPU_STATE_IDLE as usize]);
    let nice = u64::from(info.cpu_ticks[libc::CPU_STATE_NICE as usize]);
    Some((idle, user + sys + idle + nice))
}

fn vm_stats() -> Option<libc::vm_statistics64> {
    let mut vm: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count = libc::HOST_VM_INFO64_COUNT;
    // SAFETY: queries Mach VM 64-bit statistics into a local struct.
    let rc = unsafe {
        libc::host_statistics64(
            mach_host_self(),
            libc::HOST_VM_INFO64,
            (&raw mut vm).cast(),
            &raw mut count,
        )
    };
    (rc == 0).then_some(vm)
}

pub(crate) fn memory() -> Option<(u64, u64)> {
    let total = sysctl_u64(c"hw.memsize")?;
    let vm = vm_stats()?;
    let ps = page_size();
    let app = u64::from(vm.internal_page_count).saturating_sub(u64::from(vm.purgeable_count));
    let wired = u64::from(vm.wire_count);
    let compressed = u64::from(vm.compressor_page_count);
    let used = app.saturating_add(wired).saturating_add(compressed).saturating_mul(ps).min(total);
    Some((used, total))
}

#[repr(C)]
#[allow(dead_code)]
struct XswUsage {
    total: u64,
    avail: u64,
    used: u64,
    pagesize: u32,
    encrypted: libc::boolean_t,
}

fn swap_usage() -> Option<(u64, u64)> {
    let mut sw = XswUsage { total: 0, avail: 0, used: 0, pagesize: 0, encrypted: 0 };
    let mut len = size_of::<XswUsage>();
    // SAFETY: reads `vm.swapusage` struct xsw_usage into local.
    let rc = unsafe {
        libc::sysctlbyname(
            c"vm.swapusage".as_ptr(),
            (&raw mut sw).cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0).then_some((sw.used, sw.total))
}

pub(crate) fn pressure() -> Option<Pressure> {
    let (used, total) = memory()?;
    let (swap_used, swap_total) = swap_usage().unwrap_or((0, 0));
    let commit = used.saturating_add(swap_used);
    let limit = total.saturating_add(swap_total).max(commit);
    let avail = total.saturating_sub(used);
    Some(Pressure {
        commit_mb: commit >> 20,
        limit_mb: limit >> 20,
        avail_mb: avail >> 20,
    })
}

pub fn read(pid: u32, t0: u64) -> Option<Reading> {
    if process::start_time(pid) != Some(t0) {
        return None;
    }
    let mut ri: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    // SAFETY: Apple's `proc_pid_rusage` takes `(rusage_info_t *)&ri` (pointer to the struct buffer).
    let rc = unsafe { libc::proc_pid_rusage(pid as libc::c_int, libc::RUSAGE_INFO_V4, (&raw mut ri).cast()) };
    if rc != 0 {
        return None;
    }
    let (numer, denom) = timebase();
    let mach_ticks = u128::from(ri.ri_user_time).saturating_add(u128::from(ri.ri_system_time));
    let ns = mach_ticks.saturating_mul(u128::from(numer)) / u128::from(denom);
    // `Sampler` expects 100 ns ticks (1e7 ticks per core-second).
    let cpu = (ns / 100) as u64;
    let phys = if ri.ri_phys_footprint > 0 { ri.ri_phys_footprint } else { ri.ri_resident_size };
    Some(Reading {
        cpu,
        memory: phys,
        working_set: ri.ri_resident_size,
        private: phys,
        read: ri.ri_diskio_bytesread,
        write: ri.ri_diskio_byteswritten,
    })
}
