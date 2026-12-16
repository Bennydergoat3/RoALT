//! macOS process QoS & priority limits via `setpriority` (`PRIO_PROCESS`, `PRIO_DARWIN_PROCESS`)
//! and Apple Silicon P-core / E-core topology detection via `sysctlbyname`.

use std::sync::OnceLock;

use super::{Job, Lp, Tier};
use crate::error::{AppError, Result};
use crate::instances::process;

fn verify_client(pid: u32, t0: u64) -> Result<()> {
    if process::start_time(pid) != Some(t0) {
        return Err(AppError::Invalid(tr!("That client has closed.")));
    }
    Ok(())
}

fn new_job() -> Result<Job> {
    Ok(Job)
}

pub(crate) fn set_cap(_job: &Job, _cap: Option<u8>) -> Result<()> {
    Ok(())
}

pub(super) fn assign_job(pid: u32, t0: u64, cap: Option<u8>) -> Result<Job> {
    verify_client(pid, t0)?;
    let job = new_job()?;
    set_cap(&job, cap)?;
    Ok(job)
}

pub fn trim(pid: u32, t0: u64) -> Result<()> {
    verify_client(pid, t0)
}

pub(super) fn set_affinity(pid: u32, t0: u64, _mask: Option<u64>) -> Result<()> {
    verify_client(pid, t0)
}

pub(super) fn set_tier(pid: u32, t0: u64, tier: Tier) -> Result<()> {
    verify_client(pid, t0)?;
    // SAFETY: `setpriority` modifies scheduling/Darwin background QoS for verified PID.
    unsafe {
        match tier {
            Tier::Eco => {
                if libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, 10) != 0 {
                    let e = std::io::Error::last_os_error();
                    log::debug!("process {pid}: nice(10) failed: {e}");
                }
                if libc::setpriority(libc::PRIO_DARWIN_PROCESS, pid as libc::id_t, libc::PRIO_DARWIN_BG) != 0 {
                    let e = std::io::Error::last_os_error();
                    log::debug!("process {pid}: PRIO_DARWIN_BG on failed: {e}");
                }
            }
            Tier::Normal => {
                let _ = libc::setpriority(libc::PRIO_DARWIN_PROCESS, pid as libc::id_t, 0);
                let _ = libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, 0);
            }
            Tier::Boost => {
                let _ = libc::setpriority(libc::PRIO_DARWIN_PROCESS, pid as libc::id_t, 0);
                // Negative nice values require root on macOS; fall back cleanly to 0 if denied.
                if libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, -4) != 0 {
                    let _ = libc::setpriority(libc::PRIO_PROCESS, pid as libc::id_t, 0);
                }
            }
        }
    }
    Ok(())
}

pub fn reset_followed(pid: u32, t0: u64) -> bool {
    if let Err(e) = set_tier(pid, t0, Tier::Normal) {
        log::debug!("could not reset the limits of client {pid}: {e}");
    }
    false
}

fn sysctl_u32(name: &std::ffi::CStr) -> Option<u32> {
    let mut val: u32 = 0;
    let mut len = size_of::<u32>();
    // SAFETY: reads one u32 sysctl into a local.
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&raw mut val).cast(),
            &raw mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == size_of::<u32>()).then_some(val)
}

pub(super) fn topology() -> &'static Option<Vec<Lp>> {
    static TOPOLOGY: OnceLock<Option<Vec<Lp>>> = OnceLock::new();
    TOPOLOGY.get_or_init(|| {
        let p = sysctl_u32(c"hw.perflevel0.logicalcpu").unwrap_or(0);
        let e = sysctl_u32(c"hw.perflevel1.logicalcpu").unwrap_or(0);
        let total = (p + e).min(64);
        if total == 0 || e == 0 {
            return None;
        }
        let mut lps = Vec::with_capacity(total as usize);
        for i in 0..p.min(64) {
            lps.push(Lp { index: i, core: i as u8, class: 1, llc: 0, l3: 0 });
        }
        for i in 0..e.min(64u32.saturating_sub(p)) {
            let idx = p + i;
            lps.push(Lp { index: idx, core: idx as u8, class: 0, llc: 0, l3: 0 });
        }
        Some(lps)
    })
}
