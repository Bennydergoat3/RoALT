//! Linux Roblox launcher discovery and execution for Sober and Cordial.
//!
//! Discovery order:
//! 1. Explicit `ROALT_LAUNCHER` override (Sober, Cordial, or custom wrapper)
//! 2. Sober Flatpak (`org.vinegarhq.Sober`)
//! 3. Cordial direct loader (`ROALT_CORDIAL_RUN` / `cordial-run` + verified build)
//! 4. Cordial CLI (`cordial`) or Flatpak (`io.github.luohoa97.Cordial`)

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::{Map, Value};

use crate::error::{AppError, Result};
use crate::launcher::Join;
use crate::launcher::follow::ClientLog;
use crate::launcher::sober::{self, flatpak_scope};
use crate::platform::host_command;
use crate::storage::Db;
use crate::vault::Secret;

use super::ClientExe;

pub const CORDIAL_FLATPAK_ID: &str = "io.github.luohoa97.Cordial";
pub const SOBER_SENTINEL: &str = "/var/run/roalt-flatpak-sober";
pub const CORDIAL_SENTINEL: &str = "/var/run/roalt-flatpak-cordial";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxRuntime {
    CordialDirect,
    CordialCli,
    FlatpakCordial,
    FlatpakSober,
    Custom,
}

#[derive(Debug, Clone)]
pub struct CordialBuild {
    pub loader: PathBuf,
    pub lib_dir: PathBuf,
    pub apk: PathBuf,
}

pub struct LinuxLaunch<'a> {
    pub db: &'a Db,
    pub data_dir: &'a Path,
    pub user_id: i64,
    pub username: &'a str,
    pub cookie: &'a Secret,
    pub browser_tracker_id: i64,
    pub multi_instance: bool,
    pub fps_cap: Option<u32>,
    pub low_graphics: bool,
    pub fflags: &'a [(&'a str, &'a str)],
    pub join: &'a Join,
}

pub struct Started {
    pub pid: u32,
    pub started: u64,
    pub warning: Option<String>,
}

pub fn devctl_socket_for_pid(pid: u32) -> Option<PathBuf> {
    let name = cordial_profile_of(pid)?;
    cordial_data_dirs().into_iter().map(|d| d.join("profiles").join(&name).join("devctl.sock")).find(|s| s.exists())
}

fn cordial_profile_of(pid: u32) -> Option<String> {
    let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<&str> = cmd.split(|&b| b == 0).filter_map(|s| std::str::from_utf8(s).ok()).collect();
    args.windows(2).find_map(|w| (w[0] == "--profile").then(|| w[1].to_owned()))
}

fn xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::platform::home_dir().map(|h| h.join(".local").join("share")))
}

fn xdg_cache_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| crate::platform::home_dir().map(|h| h.join(".cache")))
}

fn cordial_data_dir() -> Option<PathBuf> {
    xdg_data_home().map(|d| d.join("cordial"))
}

fn cordial_flatpak_data_dir() -> Option<PathBuf> {
    crate::platform::home_dir().map(|h| h.join(".var/app").join(CORDIAL_FLATPAK_ID).join("data/cordial"))
}

fn cordial_data_dirs() -> Vec<PathBuf> {
    cordial_data_dir().into_iter().chain(cordial_flatpak_data_dir()).collect()
}

fn in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&paths) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn cordial_loader() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ROALT_CORDIAL_RUN").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    in_path("cordial-run")
        .or_else(|| crate::platform::home_dir().map(|h| h.join(".local/bin/cordial-run")).filter(|p| p.is_file()))
        .or_else(|| crate::platform::home_dir().map(|h| h.join("bin/cordial-run")).filter(|p| p.is_file()))
}

fn latest_cordial_build(loader: &Path) -> Option<CordialBuild> {
    let mut stores = Vec::new();
    if let Some(d) = xdg_data_home() {
        stores.push(d.join("cordial/builds"));
    }
    if let Some(c) = xdg_cache_home() {
        stores.push(c.join("cordial/builds"));
    }
    let mut candidates = Vec::new();
    for store in stores {
        let Ok(entries) = std::fs::read_dir(store) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            let lib = dir.join("libroblox.so");
            let apk = dir.join("base.apk");
            let ok = lib.metadata().is_ok_and(|m| m.is_file() && m.len() > 0)
                && apk.metadata().is_ok_and(|m| m.is_file() && m.len() > 0);
            if ok {
                let mtime = lib.metadata().and_then(|m| m.modified()).ok();
                candidates.push((dir, apk, mtime));
            }
        }
    }
    candidates.sort_by_key(|a| std::cmp::Reverse(a.2));
    let (lib_dir, apk, _) = candidates.into_iter().next()?;
    Some(CordialBuild { loader: loader.to_path_buf(), lib_dir, apk })
}

fn detect_runtime(exe: &Path) -> LinuxRuntime {
    let s = exe.to_string_lossy();
    if s == SOBER_SENTINEL {
        return LinuxRuntime::FlatpakSober;
    }
    if s == CORDIAL_SENTINEL {
        return LinuxRuntime::FlatpakCordial;
    }
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if name == "cordial-run" {
        LinuxRuntime::CordialDirect
    } else if name.contains("cordial") {
        LinuxRuntime::CordialCli
    } else if name.contains("sober") {
        LinuxRuntime::FlatpakSober
    } else {
        LinuxRuntime::Custom
    }
}

pub fn roblox_own() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ROALT_LAUNCHER").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    if flatpak_scope(sober::APP_ID).is_some() {
        return Some(PathBuf::from(SOBER_SENTINEL));
    }
    if let Some(loader) = cordial_loader()
        && latest_cordial_build(&loader).is_some()
    {
        return Some(loader);
    }
    in_path("cordial").or_else(|| flatpak_scope(CORDIAL_FLATPAK_ID).map(|_| PathBuf::from(CORDIAL_SENTINEL)))
}

pub fn not_installed() -> AppError {
    AppError::Invalid(tr!("Sober isn't installed. Install it from Flathub (org.vinegarhq.Sober), open it once, then try again."))
}

pub fn find() -> Result<ClientExe> {
    roblox_own().map(|path| ClientExe { path, bootstrapper: true }).ok_or_else(not_installed)
}

pub fn handler() -> Option<PathBuf> {
    let out = host_command("xdg-mime")
        .args(["query", "default", "x-scheme-handler/roblox-player"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let desktop = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if desktop.is_empty() {
        return None;
    }
    if desktop.eq_ignore_ascii_case("roalt.desktop") || desktop.to_ascii_lowercase().contains("roalt") {
        return crate::platform::self_exe().ok().or_else(|| Some(PathBuf::from("/usr/bin/roalt")));
    }
    if desktop.eq_ignore_ascii_case("org.vinegarhq.Sober.desktop") {
        return Some(PathBuf::from(SOBER_SENTINEL));
    }
    if desktop.to_ascii_lowercase().contains("cordial") {
        return cordial_loader().or_else(|| in_path("cordial")).or_else(|| Some(PathBuf::from(CORDIAL_SENTINEL)));
    }
    Some(PathBuf::from(desktop))
}

pub fn is_roalt(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("roalt") || n.to_ascii_lowercase().starts_with("roalt-"))
}

pub fn managed_by_bootstrapper(_exe: &ClientExe) -> bool {
    true
}

pub fn channel() -> Option<String> {
    None
}

pub fn bootstrapper_version(_exe: &ClientExe) -> Option<String> {
    None
}

pub fn installed_build(_version: &str) -> Option<PathBuf> {
    None
}

pub(crate) fn versions_dirs() -> Vec<PathBuf> {
    Vec::new()
}

fn mobile_join_url(join: &Join) -> Option<String> {
    match join {
        Join::Game { place_id, launch_data } => {
            let mut u = format!("roblox://experiences/start?placeId={place_id}");
            if let Some(d) = launch_data {
                u.push_str("&launchData=");
                u.push_str(&url::form_urlencoded::byte_serialize(d.as_bytes()).collect::<String>());
            }
            Some(u)
        }
        Join::Job { place_id, job_id } => Some(format!(
            "roblox://experiences/start?placeId={place_id}&gameInstanceId={}",
            url::form_urlencoded::byte_serialize(job_id.as_bytes()).collect::<String>()
        )),
        Join::Private { place_id, link_code, access_code } => {
            let mut u = format!("roblox://experiences/start?placeId={place_id}");
            if let Some(code) = link_code {
                u.push_str("&linkCode=");
                u.push_str(&url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>());
            } else if let Some(code) = access_code {
                u.push_str("&accessCode=");
                u.push_str(&url::form_urlencoded::byte_serialize(code.as_bytes()).collect::<String>());
            }
            Some(u)
        }
        Join::Follow { .. } => None,
    }
}

fn parse_fflag_value(key: &str, val: &str) -> Value {
    let trimmed = val.trim();
    if (key.starts_with("FFlag") || key.starts_with("DFFlag") || key.starts_with("SFFlag"))
        && trimmed.eq_ignore_ascii_case("true")
    {
        return Value::Bool(true);
    }
    if (key.starts_with("FFlag") || key.starts_with("DFFlag") || key.starts_with("SFFlag"))
        && trimmed.eq_ignore_ascii_case("false")
    {
        return Value::Bool(false);
    }
    if (key.starts_with("FInt") || key.starts_with("DFInt") || key.starts_with("SFInt"))
        && let Ok(n) = trimmed.parse::<i64>()
    {
        return Value::from(n);
    }
    Value::String(val.to_owned())
}

fn filter_linux_fflags(fflags: &[(&str, &str)], fps_cap: Option<u32>) -> Map<String, Value> {
    const WIN_ONLY_PREFIXES: [&str; 3] = ["FFlagDebugGraphicsPreferD3D", "FFlagDebugGraphicsDisableDirect3D", "DFFlagDebugRenderForceTechnologyVoxel"];
    let mut map = Map::new();
    for &(k, v) in fflags {
        if WIN_ONLY_PREFIXES.iter().any(|p| k.starts_with(p)) {
            continue;
        }
        map.insert(k.to_owned(), parse_fflag_value(k, v));
    }
    if let Some(fps) = fps_cap {
        map.insert("DFIntTaskSchedulerTargetFps".into(), Value::from(fps));
    }
    map
}

fn write_restricted(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
    }
    std::fs::write(path, bytes)?;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

fn prepare_cordial_profile(ctx: &LinuxLaunch<'_>, base: Option<PathBuf>) -> Result<(String, Option<PathBuf>)> {
    let profile_name = format!("roalt_{}", ctx.user_id);
    let base = base.ok_or_else(|| AppError::Internal("Could not determine XDG_DATA_HOME for Cordial.".into()))?;
    let profile_dir = base.join("profiles").join(&profile_name);
    std::fs::create_dir_all(&profile_dir)?;
    let _ = std::fs::set_permissions(&profile_dir, std::fs::Permissions::from_mode(0o700));
    // Seed profile auth files (0600); cleaned up on exit via `cleanup_profile_secrets`.
    write_restricted(&profile_dir.join("cookies"), format!(".ROBLOSECURITY={}\n", ctx.cookie.expose()).as_bytes())?;
    let identity = serde_json::json!({ "userId": ctx.user_id, "username": ctx.username });
    write_restricted(&profile_dir.join("identity"), identity.to_string().as_bytes())?;
    let flags_map = filter_linux_fflags(ctx.fflags, ctx.fps_cap);
    if flags_map.is_empty() {
        return Ok((profile_name, None));
    }
    let mut merged: Map<String, Value> =
        std::fs::read_to_string(profile_dir.join("flags.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    merged.extend(flags_map);
    let file = profile_dir.join("roalt-flags.json");
    let written = std::fs::write(&file, Value::Object(merged).to_string()).inspect_err(|e| log::warn!("FFlags skipped: {}: {e}", file.display()));
    Ok((profile_name, written.ok().map(|()| file)))
}

pub fn start_with(exe: &ClientExe, uri: &Secret, extra: &[String], ctx: &LinuxLaunch<'_>) -> Result<Started> {
    let runtime = detect_runtime(&exe.path);
    let mut cmd: Command;
    let mut logs = Vec::new();
    let mut warning = None;
    let mut own_network = false;

    match runtime {
        LinuxRuntime::CordialDirect => {
            let build = latest_cordial_build(&exe.path)
                .ok_or_else(|| AppError::Invalid("Cordial build (libroblox.so + base.apk) not found. Open Cordial once to download Roblox.".into()))?;
            let (profile_name, flags_path) = prepare_cordial_profile(ctx, cordial_data_dir())?;
            let join_arg = mobile_join_url(ctx.join).unwrap_or_else(|| uri.expose().to_owned());
            cmd = host_command(&build.loader);
            cmd.args(["--lib-dir"])
                .arg(&build.lib_dir)
                .args(["--apk"])
                .arg(&build.apk)
                .args(["--host-libc", "--game-activity", "--run", "0", "--profile", &profile_name, "--join-url", &join_arg]);
            cmd.env("CORDIAL_SECRET_STORE", "file")
                .env("CORDIAL_DEV_CONTROL", "1")
                .env("CORDIAL_DEEPLINK_CARRY_TICKET", "0");
            if let Some(fp) = flags_path {
                cmd.env("CORDIAL_FLAGS", fp);
            }
        }
        LinuxRuntime::CordialCli | LinuxRuntime::FlatpakCordial => {
            let cordial = || match flatpak_scope(CORDIAL_FLATPAK_ID).filter(|_| runtime == LinuxRuntime::FlatpakCordial) {
                Some(scope) => {
                    let mut c = host_command("flatpak");
                    c.args(["run", scope, CORDIAL_FLATPAK_ID]);
                    c
                }
                None => host_command(&exe.path),
            };
            let base = if runtime == LinuxRuntime::FlatpakCordial { cordial_flatpak_data_dir() } else { cordial_data_dir() };
            let (profile_name, flags_path) = prepare_cordial_profile(ctx, base)?;
            let join_arg = mobile_join_url(ctx.join).unwrap_or_else(|| uri.expose().to_owned());
            let has_profile_flag = cordial()
                .arg("--help")
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("--profile"));
            cmd = cordial();
            if has_profile_flag {
                cmd.args(["--profile", &profile_name, "--play", &join_arg]);
            } else {
                cmd.arg(uri.expose());
            }
            cmd.env("CORDIAL_SECRET_STORE", "file").env("CORDIAL_DEV_CONTROL", "1");
            if let Some(fp) = flags_path {
                cmd.env("CORDIAL_FLAGS", fp);
            }
        }
        LinuxRuntime::FlatpakSober => {
            let prepared = sober::prepare(ctx, filter_linux_fflags(ctx.fflags, None), uri)?;
            logs = sober::logs_of(&prepared.home);
            (cmd, warning, own_network) = (prepared.command, prepared.warning, prepared.own_network);
        }
        LinuxRuntime::Custom => {
            cmd = host_command(&exe.path);
            cmd.arg(uri.expose());
        }
    }

    let (log, output) = ClientLog::create(ctx.browser_tracker_id, logs)?;
    cmd.args(extra).stdin(Stdio::null()).stderr(Stdio::from(output.try_clone()?)).stdout(Stdio::from(output));
    let mut child = cmd.spawn().map_err(|e| AppError::Internal(tr!("Could not start Roblox: {why}", why = e)))?;
    let pid = child.id();
    let started = crate::instances::process::start_time(pid).unwrap_or_else(|| {
        log::warn!("Roblox client pid {pid} start time unreadable; tracking it without one");
        crate::instances::process::UNREAD_START
    });
    let network = own_network.then(|| sober::connect(pid)).transpose().inspect_err(|_| {
        if let Err(e) = crate::instances::process::close(pid, Some(started), true, Duration::ZERO) {
            log::warn!("a Sober window without a network couldn't be closed: {e}");
        }
        let _ = child.wait();
    })?;
    log.follow(child, started, network);
    Ok(Started { pid, started, warning })
}

pub fn cleanup_profile_secrets() {
    sober::forget_logins();
    let in_use: Vec<String> = crate::instances::process::roblox_processes().into_iter().filter_map(|p| cordial_profile_of(p.pid)).collect();
    for entry in cordial_data_dirs().into_iter().filter_map(|d| std::fs::read_dir(d.join("profiles")).ok()).flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("roalt_") || in_use.contains(&name) {
            continue;
        }
        for f in ["cookies", "identity"] {
            let _ = std::fs::remove_file(entry.path().join(f));
        }
    }
}
