//! macOS multi-instance coordination.
//! Unlinks Roblox's POSIX singleton semaphore before launch and protects shared local storage
//! by making RobloxCookies.dat / appStorage.json read-only (0o444) while RoALT clients run.

use std::ffi::CStr;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

use super::process;
use crate::error::Result;
use crate::model::MultiInstanceStatus;

const SINGLETON_NAME: &CStr = c"/RobloxPlayerUniq";

static ACTIVE_GLOBAL: AtomicBool = AtomicBool::new(false);

pub fn prepare_macos_launch() {
    if !ACTIVE_GLOBAL.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: unlinks the POSIX named semaphore if present; ENOENT is harmless.
    unsafe {
        libc::sem_unlink(SINGLETON_NAME.as_ptr());
    }
}

pub struct Multi {
    active: Mutex<bool>,
    locked_files: Mutex<Vec<PathBuf>>,
    survivors: Mutex<Vec<(u32, u64)>>,
    launches: AtomicUsize,
}

pub struct Launching<'a>(&'a Multi);

impl Drop for Launching<'_> {
    fn drop(&mut self) {
        self.0.launches.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Drop for Multi {
    fn drop(&mut self) {
        self.release_shared();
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
            locked_files: Mutex::new(Vec::new()),
            survivors: Mutex::new(Vec::new()),
            launches: AtomicUsize::new(0),
        }
    }

    pub fn enable(&self) -> Result<()> {
        *self.active.lock().unwrap_or_else(|e| e.into_inner()) = true;
        ACTIVE_GLOBAL.store(true, Ordering::Release);
        prepare_macos_launch();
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
        ACTIVE_GLOBAL.store(false, Ordering::Release);
        self.release_shared();
    }

    pub fn is_active(&self) -> bool {
        *self.active.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn lock_shared(&self) {
        let mut locked = self.locked_files.lock().unwrap_or_else(|e| e.into_inner());
        if !locked.is_empty() {
            return;
        }
        for path in shared_files() {
            if path.is_file() {
                if let Err(e) = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)) {
                    log::debug!("could not protect {}: {e}", path.display());
                } else {
                    locked.push(path);
                }
            }
        }
    }

    pub fn release_shared(&self) {
        let mut locked = self.locked_files.lock().unwrap_or_else(|e| e.into_inner());
        for path in locked.drain(..) {
            if path.is_file() {
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644));
            }
        }
    }

    pub fn launching(&self, protect: bool) -> Launching<'_> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        if protect && self.is_active() {
            self.lock_shared();
        }
        Launching(self)
    }

    pub fn release_if(&self, idle: impl FnOnce() -> bool) {
        if self.launches.load(Ordering::SeqCst) == 0 && !self.has_survivors() && idle() {
            self.release_shared();
        }
    }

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
        let active = self.is_active();
        MultiInstanceStatus {
            enabled,
            active,
            protect_shared_login,
            blocked_by: Vec::new(),
            message: None,
        }
    }
}

fn shared_files() -> Vec<PathBuf> {
    let Some(home) = crate::platform::home_dir() else { return Vec::new() };
    let local_storage = home.join("Library").join("Roblox").join("LocalStorage");
    vec![
        local_storage.join("RobloxCookies.dat"),
        local_storage.join("appStorage.json"),
    ]
}
