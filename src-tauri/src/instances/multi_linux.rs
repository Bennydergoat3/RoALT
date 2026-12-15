//! Linux multi-instance coordination.
//! On Linux, Cordial isolates each account via `--profile roalt_<uid>` and Sober isolates
//! via per-account `HOME` directories, so no global singleton mutex needs patching.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use super::process;
use crate::error::Result;
use crate::model::MultiInstanceStatus;

pub struct Multi {
    active: Mutex<bool>,
    survivors: Mutex<Vec<(u32, u64)>>,
    launches: AtomicUsize,
}

pub struct Launching<'a>(&'a Multi);

impl Drop for Launching<'_> {
    fn drop(&mut self) {
        self.0.launches.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Default for Multi {
    fn default() -> Self {
        Self::new()
    }
}

impl Multi {
    pub fn new() -> Multi {
        Multi {
            active: Mutex::new(false),
            survivors: Mutex::new(Vec::new()),
            launches: AtomicUsize::new(0),
        }
    }

    pub fn enable(&self) -> Result<()> {
        *self.active.lock().unwrap_or_else(|e| e.into_inner()) = true;
        Ok(())
    }

    pub fn take_over(&self) -> Result<()> {
        self.enable()
    }

    pub fn clear_holders_cache(&self) {}

    pub fn roblox_helper_holders(&self) -> Vec<(u32, Option<u64>)> {
        Vec::new()
    }

    pub fn disable(&self) {
        *self.active.lock().unwrap_or_else(|e| e.into_inner()) = false;
    }

    pub fn is_active(&self) -> bool {
        *self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn lock_shared(&self) {}

    pub fn release_shared(&self) {}

    pub fn launching(&self, _protect: bool) -> Launching<'_> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        Launching(self)
    }

    pub fn release_if(&self, _idle: impl FnOnce() -> bool) {}

    pub fn in_flight(&self) -> bool {
        self.launches.load(Ordering::SeqCst) > 0
    }

    pub fn adopt(&self, clients: &[(u32, u64)]) {
        let mut surv = self.survivors.lock().unwrap_or_else(|e| e.into_inner());
        surv.clear();
        for &(pid, t0) in clients {
            if process::start_time(pid) == Some(t0) {
                surv.push((pid, t0));
            }
        }
    }

    pub fn has_survivors(&self) -> bool {
        let mut surv = self.survivors.lock().unwrap_or_else(|e| e.into_inner());
        surv.retain(|&(pid, t0)| process::start_time(pid) == Some(t0));
        !surv.is_empty()
    }

    pub fn status(&self, enabled: bool, protect_shared_login: bool) -> MultiInstanceStatus {
        MultiInstanceStatus {
            enabled,
            active: self.is_active(),
            protect_shared_login,
            blocked_by: Vec::new(),
            message: None,
        }
    }
}
