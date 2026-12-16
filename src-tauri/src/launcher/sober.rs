//! Runs Sober once per account: each launch gets its own home folder and, when several run, its own network.
//! Sober itself allows one copy per data folder and holds a fixed local port.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::client::LinuxLaunch;
use super::client_settings;
use crate::error::{AppError, Result};
use crate::instances::process;
use crate::platform::{home_dir, host_command, restrict_path};
use crate::vault::Secret;

pub const APP_ID: &str = "org.vinegarhq.Sober";
const DOWNLOADED: [&str; 4] = ["packages", "assets", "exe", "asset_overlay"];
const SEEDED: [&str; 2] = ["config/sober/config.json", "data/sober/state"];
const LOGS: [&str; 2] = ["data/sober/appData/logs", "data/sober/sober_logs"];
const COPIES: &str = "roalt-copies.json";
const FLAGS: &str = "roalt-flags.json";
const CLOSING: Duration = Duration::from_secs(5);

fn profiles() -> Option<PathBuf> {
    Some(crate::data_dir().ok()?.0.join("sober-profiles"))
}

fn profile(root: &Path, user_id: i64) -> PathBuf {
    root.join(format!("roalt_{user_id}"))
}

fn app_dir(home: &Path) -> PathBuf {
    home.join(".var/app").join(APP_ID)
}

pub fn logs_of(home: &Path) -> Vec<PathBuf> {
    LOGS.map(|l| app_dir(home).join(l)).into()
}

// `flatpak run` looks in the system installation first, even when the app is installed for the user only.
pub fn flatpak_scope(app_id: &str) -> Option<&'static str> {
    ["--user", "--system"].into_iter().find(|scope| {
        host_command("flatpak")
            .args(["info", scope, app_id])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    })
}

pub struct Prepared {
    pub command: Command,
    pub home: PathBuf,
    pub warning: Option<String>,
}

pub fn prepare(ctx: &LinuxLaunch<'_>, flags: Map<String, Value>, link: &Secret) -> Result<Prepared> {
    let scope = flatpak_scope(APP_ID).ok_or_else(super::client::not_installed)?;
    let real_home = home_dir().ok_or_else(|| AppError::Internal("HOME is not set.".into()))?;
    let main = app_dir(&real_home);
    if !main.join("data/sober").is_dir() {
        return Err(AppError::Invalid(tr!("Open Sober once so it can download Roblox, then launch again.")));
    }
    let home = profile(&ctx.data_dir.join("sober-profiles"), ctx.user_id);
    if !until(CLOSING, || !homes_in_use().contains(&home)) {
        return Err(AppError::Invalid(tr!("This account's last Sober window is still open. Close it, then launch again.")));
    }
    let own_network = own_network(ctx.multi_instance, !homes_in_use().is_empty(), can_isolate)?;
    let app = app_dir(&home);
    std::fs::create_dir_all(app.join("data/sober"))?;
    restrict_path(&home, true);
    refresh(&main, &app, &home.join(COPIES)).map_err(|why| AppError::Internal(tr!("Could not copy Roblox for this account: {why}", why = why)))?;
    let warning = apply_flags(&app.join("config/sober/config.json"), &home.join(FLAGS), flags).err();
    let settings = app.join("data/sober/appData/GlobalBasicSettings_13.xml");
    client_settings::apply_to_profile(ctx.db, ctx.user_id, settings, ctx.fps_cap.unwrap_or(0), ctx.low_graphics);

    let x11 = std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) && std::env::var_os("ROALT_SOBER_DISPLAY").is_none_or(|d| d != "wayland");
    let args = command_line(own_network, scope, x11);
    let mut command = host_command(&args[0]);
    command.args(&args[1..]).arg(link.expose());
    command.env("FLATPAK_USER_DIR", flatpak_user_dir(&real_home)).env("HOME", &home);
    for name in ["XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"] {
        command.env_remove(name);
    }
    let authority = real_home.join(".Xauthority");
    if std::env::var_os("XAUTHORITY").is_none() && authority.is_file() {
        command.env("XAUTHORITY", authority);
    }
    Ok(Prepared { command, home, warning })
}

fn flatpak_user_dir(home: &Path) -> PathBuf {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("FLATPAK_USER_DIR").or_else(|| Some(set("XDG_DATA_HOME")?.join("flatpak"))).unwrap_or_else(|| home.join(".local/share/flatpak"))
}

fn own_network(multi: bool, others: bool, can_isolate: impl FnOnce() -> bool) -> Result<bool> {
    if !multi {
        return if others { Err(AppError::Invalid(tr!("Another Sober window is open. Close it, or turn on multi-instance to run several accounts."))) } else { Ok(false) };
    }
    match (can_isolate(), others) {
        (false, true) => Err(AppError::Invalid(tr!(
            "Sober only lets one window run at a time unless each has its own network, and this PC can't give it one. Install {package} with your package manager, then launch again.",
            package = "passt"
        ))),
        (own, _) => Ok(own),
    }
}

// pasta runs its command as user 0 of a new user namespace; the session bus only accepts the real user id.
fn isolated() -> Vec<String> {
    // SAFETY: both only read this process's own ids.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
    ["pasta", "--config-net", "--quiet", "--", "unshare", "--user"]
        .map(str::to_owned)
        .into_iter()
        .chain([format!("--map-user={uid}"), format!("--map-group={gid}"), "--".to_owned()])
        .collect()
}

fn can_isolate() -> bool {
    static WORKS: OnceLock<()> = OnceLock::new();
    if WORKS.get().is_some() {
        return true;
    }
    let line = isolated();
    let done = host_command(&line[0]).args(&line[1..]).arg("true").stdin(Stdio::null()).stdout(Stdio::null()).output();
    match done {
        Ok(o) if o.status.success() => WORKS.set(()).is_ok() || WORKS.get().is_some(),
        Ok(o) => {
            log::warn!("Sober can't get its own network: {}", String::from_utf8_lossy(&o.stderr).trim());
            false
        }
        Err(e) => {
            log::warn!("Sober can't get its own network: pasta didn't start: {e}");
            false
        }
    }
}

fn command_line(own_network: bool, scope: &str, x11: bool) -> Vec<String> {
    let mut line = if own_network { isolated() } else { Vec::new() };
    line.extend(["flatpak", "run", scope].map(str::to_owned));
    if x11 {
        // Sober crashes with only one of the two socket options.
        line.extend(["--socket=x11", "--nosocket=wayland", "--env=SDL_VIDEODRIVER=x11"].map(str::to_owned));
    }
    line.push(APP_ID.to_owned());
    line
}

fn home_of(pid: u32) -> Option<PathBuf> {
    let env = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let home = env.split(|&b| b == 0).find_map(|v| v.strip_prefix(b"HOME="))?;
    Some(PathBuf::from(OsString::from_vec(home.to_vec())))
}

fn homes_in_use() -> Vec<PathBuf> {
    process::roblox_processes().iter().filter_map(|p| home_of(p.pid)).collect()
}

fn until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Stamp {
    files: u64,
    bytes: u64,
    newest: u64,
}

fn stamp(dir: &Path) -> Option<Stamp> {
    let mut sum = Stamp { files: 0, bytes: 0, newest: 0 };
    let mut left = vec![dir.to_path_buf()];
    while let Some(dir) = left.pop() {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let Ok(m) = entry.metadata() else { continue };
            if m.is_dir() {
                left.push(entry.path());
                continue;
            }
            let modified = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            sum = Stamp { files: sum.files + 1, bytes: sum.bytes + m.len(), newest: sum.newest.max(modified) };
        }
    }
    Some(sum)
}

// The sandbox can't see the real home, so a link to the main Sober's files would be broken inside it.
fn refresh(main: &Path, app: &Path, note: &Path) -> std::result::Result<(), String> {
    for file in SEEDED {
        let (from, to) = (main.join(file), app.join(file));
        if from.is_file() && !to.exists() {
            copy(&from, &to)?;
        }
    }
    let mut copied: BTreeMap<String, Stamp> = std::fs::read(note).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default();
    for name in DOWNLOADED {
        let (from, to) = (main.join("data/sober").join(name), app.join("data/sober").join(name));
        let Some(now) = stamp(&from).filter(|s| s.files > 0) else { continue };
        if to.is_dir() && copied.get(name) == Some(&now) {
            continue;
        }
        let fresh = to.with_extension("roalt-new");
        remove(&fresh).map_err(|e| e.to_string())?;
        copy(&from, &fresh).inspect_err(|_| drop(remove(&fresh)))?;
        remove(&to).and_then(|()| std::fs::rename(&fresh, &to)).map_err(|e| e.to_string())?;
        copied.insert(name.to_owned(), now);
        let saved = serde_json::to_vec(&copied).map_err(std::io::Error::from).and_then(|j| std::fs::write(note, j));
        saved.map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> std::result::Result<(), String> {
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let done = host_command("cp").args(["-a", "--reflink=auto", "-T", "--"]).arg(from).arg(to).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if done.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&done.stderr).trim().to_owned()) }
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

#[derive(Serialize, Deserialize)]
struct Applied {
    ours: Value,
    was: Option<Value>,
}

fn apply_flags(config: &Path, note: &Path, set: Map<String, Value>) -> std::result::Result<(), String> {
    let skipped = |why: String| tr!("FFlags weren't applied: {why}", why = why);
    let text = match std::fs::read_to_string(config) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_owned(),
        Err(e) => return Err(skipped(e.to_string())),
    };
    let damaged = || skipped(tr!("Sober's config.json is damaged."));
    let mut root: Map<String, Value> = serde_json::from_str(&text).map_err(|_| damaged())?;
    let before = match root.get("fflags") {
        None => Map::new(),
        Some(Value::Object(flags)) => flags.clone(),
        Some(_) => return Err(damaged()),
    };
    let applied: BTreeMap<String, Applied> = std::fs::read(note).ok().and_then(|j| serde_json::from_slice(&j).ok()).unwrap_or_default();
    let mut flags = before.clone();
    for (name, a) in applied {
        if flags.get(&name) == Some(&a.ours) {
            match a.was {
                Some(was) => flags.insert(name, was),
                None => flags.remove(&name),
            };
        }
    }
    let mut now = BTreeMap::new();
    for (name, ours) in set {
        let was = flags.insert(name.clone(), ours.clone());
        now.insert(name, Applied { ours, was });
    }
    if flags == before {
        return Ok(());
    }
    root.insert("fflags".into(), flags.into());
    let save = |path: &Path, json: serde_json::Result<Vec<u8>>| -> std::result::Result<(), String> {
        let json = json.map_err(|e| skipped(e.to_string()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| skipped(e.to_string()))?;
        }
        crate::vault::backup::write_atomic(path, &json).map_err(|e| skipped(e.message()))
    };
    save(note, serde_json::to_vec(&now))?;
    save(config, serde_json::to_vec_pretty(&root))
}

pub fn forget_logins() {
    let Some(root) = profiles() else { return };
    let Ok(entries) = std::fs::read_dir(root) else { return };
    let in_use = homes_in_use();
    for home in entries.flatten().map(|e| e.path()).filter(|h| !in_use.contains(h)) {
        if let Err(e) = remove(&app_dir(&home).join("data/sober/cookies")) {
            log::warn!("a closed Sober window's login couldn't be erased: {e}");
        }
    }
}

pub fn forget_account(data_dir: &Path, user_id: i64) {
    if let Err(e) = remove(&profile(&data_dir.join("sober-profiles"), user_id)) {
        log::warn!("a removed account's Sober folder couldn't be deleted: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("roalt-sober-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn flags(json: Value) -> Map<String, Value> {
        json.as_object().unwrap().clone()
    }

    #[test]
    fn the_command_names_the_installation_and_both_sockets() {
        assert_eq!(command_line(false, "--user", false), ["flatpak", "run", "--user", APP_ID]);
        let line = command_line(true, "--system", true).join(" ");
        assert!(line.starts_with("pasta --config-net --quiet -- unshare --user --map-user="), "{line}");
        assert!(line.ends_with("-- flatpak run --system --socket=x11 --nosocket=wayland --env=SDL_VIDEODRIVER=x11 org.vinegarhq.Sober"), "{line}");
    }

    #[test]
    fn a_second_window_needs_its_own_network() {
        assert!(!own_network(true, false, || false).unwrap(), "the first one runs anyway");
        assert!(own_network(true, true, || false).is_err());
        assert!(own_network(true, true, || true).unwrap());
        assert!(!own_network(false, false, || panic!("not asked")).unwrap());
        assert!(own_network(false, true, || panic!("not asked")).is_err());
    }

    #[test]
    fn flags_come_and_go_without_touching_the_users_own() {
        let dir = temp();
        let (config, note) = (dir.join("sober/config.json"), dir.join(FLAGS));
        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, r#"{"use_opengl":true,"fflags":{"FIntMine":1,"FIntBoth":2}}"#).unwrap();
        let read = || serde_json::from_str::<Value>(&std::fs::read_to_string(&config).unwrap()).unwrap();

        apply_flags(&config, &note, flags(serde_json::json!({"FIntBoth": 9, "FIntOurs": 3}))).unwrap();
        assert_eq!(read(), serde_json::json!({"use_opengl": true, "fflags": {"FIntMine": 1, "FIntBoth": 9, "FIntOurs": 3}}));
        apply_flags(&config, &note, Map::new()).unwrap();
        assert_eq!(read(), serde_json::json!({"use_opengl": true, "fflags": {"FIntMine": 1, "FIntBoth": 2}}));

        std::fs::write(&config, "{ broken").unwrap();
        assert!(apply_flags(&config, &note, flags(serde_json::json!({"FIntOurs": 3}))).is_err());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), "{ broken", "left alone");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_profile_gets_newer_files_and_keeps_its_own_settings() {
        let dir = temp();
        let (main, app, note) = (dir.join("main"), dir.join("app"), dir.join(COPIES));
        for (file, text) in [("data/sober/packages/a/base.apk", "one"), ("config/sober/config.json", "{}"), ("data/sober/cookies", "secret")] {
            std::fs::create_dir_all(main.join(file).parent().unwrap()).unwrap();
            std::fs::write(main.join(file), text).unwrap();
        }
        let read = |file: &str| std::fs::read_to_string(app.join(file)).ok();
        refresh(&main, &app, &note).unwrap();
        assert_eq!(read("data/sober/packages/a/base.apk").as_deref(), Some("one"));
        assert_eq!(read("data/sober/cookies"), None, "the main login stays where it is");

        std::fs::write(app.join("config/sober/config.json"), "{\"mine\":1}").unwrap();
        std::fs::write(main.join("data/sober/packages/a/base.apk"), "newer").unwrap();
        refresh(&main, &app, &note).unwrap();
        assert_eq!(read("data/sober/packages/a/base.apk").as_deref(), Some("newer"));
        assert_eq!(read("config/sober/config.json").as_deref(), Some("{\"mine\":1}"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_copy_leaves_nothing_behind() {
        let dir = temp();
        std::fs::write(dir.join("file"), "not a folder").unwrap();
        assert!(copy(&dir.join("missing"), &dir.join("to")).is_err());
        assert!(copy(&dir.join("file"), &dir.join("file/below")).is_err());
        assert!(!dir.join("to").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
