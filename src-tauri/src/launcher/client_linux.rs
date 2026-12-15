//! Linux Roblox launcher discovery and execution for Cordial and Sober (Flatpak).
//!
//! Discovery order:
//! 1. Explicit `ROALT_LAUNCHER` override (Cordial, Sober, or custom wrapper)
//! 2. Cordial direct loader (`ROALT_CORDIAL_RUN` / `cordial-run` + verified build)
//! 3. Cordial CLI (`cordial`) or Flatpak (`io.github.luohoa97.Cordial`)
//! 4. Sober Flatpak (`org.vinegarhq.Sober`)

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use serde_json::{Map, Value};

use crate::error::{AppError, Result};
use crate::launcher::Join;
use crate::vault::Secret;

use super::ClientExe;

pub const CORDIAL_FLATPAK_ID: &str = "io.github.luohoa97.Cordial";
pub const SOBER_FLATPAK_ID: &str = "org.vinegarhq.Sober";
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
    pub data_dir: &'a Path,
    pub user_id: i64,
    pub username: &'a str,
    pub cookie: &'a Secret,
    pub browser_tracker_id: i64,
    pub multi_instance: bool,
    pub fps_cap: Option<u32>,
    pub fflags: &'a [(&'a str, &'a str)],
    pub join: &'a Join,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct LaunchedMeta {
    pub user_id: i64,
    pub runtime: LinuxRuntime,
    pub devctl_sock: Option<PathBuf>,
    pub profile_dir: Option<PathBuf>,
}

static PID_META: OnceLock<Mutex<HashMap<u32, LaunchedMeta>>> = OnceLock::new();

fn pid_meta() -> &'static Mutex<HashMap<u32, LaunchedMeta>> {
    PID_META.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn launched_meta(pid: u32) -> Option<LaunchedMeta> {
    pid_meta().lock().unwrap_or_else(|e| e.into_inner()).get(&pid).cloned()
}

pub fn devctl_socket_for_pid(pid: u32) -> Option<PathBuf> {
    if let Some(sock) = launched_meta(pid).and_then(|m| m.devctl_sock)
        && sock.exists()
    {
        return Some(sock);
    }
    // Also detect already-running Cordial processes by scanning `/proc/<pid>/cmdline` for `--profile`.
    let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let args: Vec<&str> = cmd.split(|&b| b == 0).filter_map(|s| std::str::from_utf8(s).ok()).collect();
    let profile = args.windows(2).find_map(|w| (w[0] == "--profile").then_some(w[1]))?;
    let sock = cordial_data_dir()?.join("profiles").join(profile).join("devctl.sock");
    sock.exists().then_some(sock)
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

fn flatpak_installed(app_id: &str) -> bool {
    in_path("flatpak").is_some()
        && Command::new("flatpak")
            .args(["info", app_id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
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
    if let Some(loader) = cordial_loader()
        && latest_cordial_build(&loader).is_some()
    {
        return Some(loader);
    }
    if let Some(cli) = in_path("cordial") {
        return Some(cli);
    }
    if flatpak_installed(CORDIAL_FLATPAK_ID) {
        return Some(PathBuf::from(CORDIAL_SENTINEL));
    }
    if flatpak_installed(SOBER_FLATPAK_ID) {
        return Some(PathBuf::from(SOBER_SENTINEL));
    }
    None
}

pub fn bootstrappers() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(loader) = cordial_loader() {
        out.push(loader);
    } else if let Some(cli) = in_path("cordial") {
        out.push(cli);
    }
    if flatpak_installed(CORDIAL_FLATPAK_ID) {
        out.push(PathBuf::from(CORDIAL_SENTINEL));
    }
    if flatpak_installed(SOBER_FLATPAK_ID) {
        out.push(PathBuf::from(SOBER_SENTINEL));
    }
    out
}

pub fn find() -> Result<ClientExe> {
    if let Some(path) = roblox_own() {
        return Ok(ClientExe { path, bootstrapper: true });
    }
    Err(AppError::Invalid(
        "No Linux Roblox runtime found. Install Sober (Flatpak org.vinegarhq.Sober) or Cordial, or set ROALT_LAUNCHER.".into(),
    ))
}

pub fn handler() -> Option<PathBuf> {
    let out = Command::new("xdg-mime")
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
        return std::env::current_exe().ok().or_else(|| Some(PathBuf::from("/usr/bin/roalt")));
    }
    if desktop.eq_ignore_ascii_case("org.vinegarhq.Sober.desktop") {
        return Some(PathBuf::from(SOBER_SENTINEL));
    }
    if desktop.to_ascii_lowercase().contains("cordial") {
        return cordial_loader().or_else(|| in_path("cordial")).or_else(|| Some(PathBuf::from(CORDIAL_SENTINEL)));
    }
    Some(PathBuf::from(desktop))
}

pub fn is_roblox(path: &Path) -> bool {
    let s = path.to_string_lossy().to_ascii_lowercase();
    s == SOBER_SENTINEL
        || s == CORDIAL_SENTINEL
        || s.contains("sober")
        || s.contains("cordial")
        || s.contains("roblox")
}

pub fn is_roalt(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("roalt") || n.to_ascii_lowercase().starts_with("roalt-"))
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    a == b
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

/// Remove WebKitGTK graphics workaround env vars that RoALT set for its own UI window
/// so launched Roblox clients keep native Vulkan / Wayland GPU acceleration.
fn clear_webview_env(cmd: &mut Command) {
    if std::env::var_os("ROALT_SET_GDK_BACKEND").is_some() {
        cmd.env_remove("GDK_BACKEND");
    }
    if std::env::var_os("ROALT_SET_WEBKIT_DMABUF").is_some() {
        cmd.env_remove("WEBKIT_DISABLE_DMABUF_RENDERER");
    }
    if std::env::var_os("ROALT_SET_WEBKIT_COMPOSITING").is_some() {
        cmd.env_remove("WEBKIT_DISABLE_COMPOSITING_MODE");
    }
    if std::env::var_os("ROALT_SET_LIBGL_SW").is_some() {
        cmd.env_remove("LIBGL_ALWAYS_SOFTWARE");
    }
    cmd.env_remove("ROALT_SET_GDK_BACKEND")
        .env_remove("ROALT_SET_WEBKIT_DMABUF")
        .env_remove("ROALT_SET_WEBKIT_COMPOSITING")
        .env_remove("ROALT_SET_LIBGL_SW");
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

fn prepare_client_log(data_dir: &Path, browser_tracker_id: i64) -> Option<(std::fs::File, std::fs::File)> {
    let dir = data_dir.join("logs").join("clients");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{browser_tracker_id}_Player_last.log"));
    let mut f = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&path).ok()?;
    let _ = writeln!(f, "[RoALT] web launch, websiteBTId is {browser_tracker_id}");
    let err_f = f.try_clone().ok()?;
    Some((f, err_f))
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

fn prepare_cordial_profile(ctx: &LinuxLaunch<'_>) -> Result<(String, PathBuf, Option<PathBuf>)> {
    let profile_name = format!("roalt_{}", ctx.user_id);
    let base = cordial_data_dir().ok_or_else(|| AppError::Internal("Could not determine XDG_DATA_HOME for Cordial.".into()))?;
    let profile_dir = base.join("profiles").join(&profile_name);
    std::fs::create_dir_all(&profile_dir)?;
    let _ = std::fs::set_permissions(&profile_dir, std::fs::Permissions::from_mode(0o700));
    // Seed profile auth files (0600); cleaned up on exit via `cleanup_profile_secrets`.
    write_restricted(&profile_dir.join("cookies"), format!(".ROBLOSECURITY={}\n", ctx.cookie.expose()).as_bytes())?;
    let identity = serde_json::json!({ "userId": ctx.user_id, "username": ctx.username });
    write_restricted(&profile_dir.join("identity"), identity.to_string().as_bytes())?;
    let flags_map = filter_linux_fflags(ctx.fflags, ctx.fps_cap);
    let flags_path = if !flags_map.is_empty() {
        let dir = ctx.data_dir.join("cordial-flags");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join(format!("{profile_name}.json"));
        let mut merged = std::fs::read_to_string(profile_dir.join("flags.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Map<String, Value>>(&s).ok())
            .unwrap_or_default();
        for (k, v) in flags_map {
            merged.insert(k, v);
        }
        if std::fs::write(&p, serde_json::to_vec_pretty(&Value::Object(merged)).unwrap_or_default()).is_ok() {
            Some(p)
        } else {
            None
        }
    } else {
        None
    };
    Ok((profile_name, profile_dir, flags_path))
}

fn merge_sober_fflags(sober_home: &Path, fflags: &[(&str, &str)], fps_cap: Option<u32>) {
    let extra = filter_linux_fflags(fflags, fps_cap);
    if extra.is_empty() {
        return;
    }
    let cfg_dir = sober_home.join(".var/app").join(SOBER_FLATPAK_ID).join("config/sober");
    let cfg_path = cfg_dir.join("config.json");
    let mut root: Map<String, Value> = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut ff = root.get("fflags").and_then(Value::as_object).cloned().unwrap_or_default();
    for (k, v) in extra {
        ff.insert(k, v);
    }
    root.insert("fflags".into(), Value::Object(ff));
    let _ = std::fs::create_dir_all(&cfg_dir);
    if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(root)) {
        let _ = crate::vault::backup::write_atomic(&cfg_path, &bytes);
    }
}

fn prepare_sober_home(ctx: &LinuxLaunch<'_>) -> Result<PathBuf> {
    let main_home = crate::platform::home_dir().ok_or_else(|| AppError::Internal("HOME is not set.".into()))?;
    if !ctx.multi_instance {
        merge_sober_fflags(&main_home, ctx.fflags, ctx.fps_cap);
        return Ok(main_home);
    }
    let iso_home = ctx.data_dir.join("sober-profiles").join(format!("roalt_{}", ctx.user_id));
    let main_app = main_home.join(".var/app").join(SOBER_FLATPAK_ID);
    let iso_app = iso_home.join(".var/app").join(SOBER_FLATPAK_ID);
    let iso_cfg = iso_app.join("config/sober");
    let iso_data = iso_app.join("data/sober");
    std::fs::create_dir_all(&iso_cfg)?;
    std::fs::create_dir_all(&iso_data)?;
    let _ = std::fs::set_permissions(&iso_home, std::fs::Permissions::from_mode(0o700));

    // Copy base config.json once if the isolated profile doesn't have one yet.
    let main_cfg = main_app.join("config/sober/config.json");
    let target_cfg = iso_cfg.join("config.json");
    if !target_cfg.exists() && main_cfg.is_file() {
        let _ = std::fs::copy(&main_cfg, &target_cfg);
    }
    // Symlink read-only APK/runtime assets from the primary Sober install so alts don't re-download ~300 MB each.
    let main_data = main_app.join("data/sober");
    for shared in ["packages", "exes", "assets"] {
        let src = main_data.join(shared);
        let dst = iso_data.join(shared);
        if src.exists() && !dst.exists() {
            let _ = std::os::unix::fs::symlink(&src, &dst);
        }
    }
    merge_sober_fflags(&iso_home, ctx.fflags, ctx.fps_cap);
    Ok(iso_home)
}

pub fn start_with(exe: &ClientExe, uri: &Secret, extra: &[String], ctx: &LinuxLaunch<'_>) -> Result<(u32, u64)> {
    let runtime = detect_runtime(&exe.path);
    let mut cmd: Command;
    let mut meta = LaunchedMeta { user_id: ctx.user_id, runtime, devctl_sock: None, profile_dir: None };

    match runtime {
        LinuxRuntime::CordialDirect => {
            let build = latest_cordial_build(&exe.path)
                .ok_or_else(|| AppError::Invalid("Cordial build (libroblox.so + base.apk) not found. Open Cordial once to download Roblox.".into()))?;
            let (profile_name, profile_dir, flags_path) = prepare_cordial_profile(ctx)?;
            let join_arg = mobile_join_url(ctx.join).unwrap_or_else(|| uri.expose().to_owned());
            cmd = Command::new(&build.loader);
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
            meta.devctl_sock = Some(profile_dir.join("devctl.sock"));
            meta.profile_dir = Some(profile_dir);
        }
        LinuxRuntime::CordialCli | LinuxRuntime::FlatpakCordial => {
            let (profile_name, profile_dir, flags_path) = prepare_cordial_profile(ctx)?;
            let join_arg = mobile_join_url(ctx.join).unwrap_or_else(|| uri.expose().to_owned());
            cmd = if runtime == LinuxRuntime::FlatpakCordial {
                let mut c = Command::new("flatpak");
                c.args(["run", CORDIAL_FLATPAK_ID]);
                c
            } else {
                Command::new(&exe.path)
            };
            let has_profile_flag = Command::new(if runtime == LinuxRuntime::FlatpakCordial { Path::new("flatpak") } else { &exe.path })
                .args(if runtime == LinuxRuntime::FlatpakCordial { vec!["run", CORDIAL_FLATPAK_ID, "--help"] } else { vec!["--help"] })
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("--profile"));
            if has_profile_flag {
                cmd.args(["--profile", &profile_name, "--play", &join_arg]);
            } else {
                cmd.arg(uri.expose());
            }
            cmd.env("CORDIAL_SECRET_STORE", "file").env("CORDIAL_DEV_CONTROL", "1");
            if let Some(fp) = flags_path {
                cmd.env("CORDIAL_FLAGS", fp);
            }
            meta.devctl_sock = Some(profile_dir.join("devctl.sock"));
            meta.profile_dir = Some(profile_dir);
        }
        LinuxRuntime::FlatpakSober => {
            let sober_home = prepare_sober_home(ctx)?;
            cmd = Command::new("flatpak");
            cmd.args(["run", "--file-forwarding", SOBER_FLATPAK_ID, "--", "@@", uri.expose(), "@@"]);
            if ctx.multi_instance {
                cmd.env("HOME", &sober_home);
                meta.profile_dir = Some(sober_home);
            }
        }
        LinuxRuntime::Custom => {
            cmd = Command::new(&exe.path);
            cmd.arg(uri.expose());
        }
    }

    for a in extra {
        cmd.arg(a);
    }
    clear_webview_env(&mut cmd);
    cmd.stdin(Stdio::null());
    if let Some((out_f, err_f)) = prepare_client_log(ctx.data_dir, ctx.browser_tracker_id) {
        cmd.stdout(Stdio::from(out_f)).stderr(Stdio::from(err_f));
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }

    let child = cmd.spawn().map_err(|e| AppError::Internal(tr!("Could not start Roblox: {why}", why = e)))?;
    let pid = child.id();
    let started = crate::instances::process::start_time(pid).unwrap_or_else(|| {
        log::warn!("Roblox client pid {pid} start time unreadable; tracking it without one");
        crate::instances::process::UNREAD_START
    });
    pid_meta().lock().unwrap_or_else(|e| e.into_inner()).insert(pid, meta);
    Ok((pid, started))
}

#[allow(dead_code)]
pub fn start(exe: &ClientExe, uri: &Secret, extra: &[String]) -> Result<(u32, u64)> {
    let runtime = detect_runtime(&exe.path);
    let mut cmd = match runtime {
        LinuxRuntime::FlatpakSober => {
            let mut c = Command::new("flatpak");
            c.args(["run", "--file-forwarding", SOBER_FLATPAK_ID, "--", "@@", uri.expose(), "@@"]);
            c
        }
        LinuxRuntime::FlatpakCordial => {
            let mut c = Command::new("flatpak");
            c.args(["run", CORDIAL_FLATPAK_ID, uri.expose()]);
            c
        }
        _ => {
            let mut c = Command::new(&exe.path);
            c.arg(uri.expose());
            c
        }
    };
    for a in extra {
        cmd.arg(a);
    }
    clear_webview_env(&mut cmd);
    let child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::Internal(tr!("Could not start Roblox: {why}", why = e)))?;
    let pid = child.id();
    let started = crate::instances::process::start_time(pid).unwrap_or(crate::instances::process::UNREAD_START);
    Ok((pid, started))
}

/// Scrub plaintext Cordial profile cookie/identity files whenever no running process owns that profile.
pub fn cleanup_profile_secrets() {
    let Some(profiles_root) = cordial_data_dir().map(|d| d.join("profiles")) else { return };
    let Ok(entries) = std::fs::read_dir(&profiles_root) else { return };
    let active_profiles: Vec<String> = crate::instances::process::roblox_processes()
        .into_iter()
        .filter_map(|p| {
            let pid = p.pid;
            let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
            let args: Vec<&str> = cmd.split(|&b| b == 0).filter_map(|s| std::str::from_utf8(s).ok()).collect();
            args.windows(2).find_map(|w| (w[0] == "--profile").then(|| w[1].to_owned()))
        })
        .collect();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("roalt_") || active_profiles.iter().any(|p| p == &name) {
            continue;
        }
        let dir = entry.path();
        for f in ["cookies", "identity"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
    }
}
