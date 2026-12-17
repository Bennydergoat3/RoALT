#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(not(target_os = "linux"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_os = "linux"))]
use std::process::{Command, Stdio};
#[cfg(windows)]
use std::time::SystemTime;

#[cfg(windows)]
use windows::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD, REG_ROUTINE_FLAGS, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegDeleteKeyValueW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
#[cfg(windows)]
use windows::core::{HSTRING, PCWSTR};

#[cfg(not(target_os = "linux"))]
use crate::error::{AppError, Result};
#[cfg(not(target_os = "linux"))]
use crate::vault::Secret;

#[cfg(windows)]
const PLAYER: &str = "RobloxPlayerBeta.exe";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientExe {
    pub path: PathBuf,
    pub bootstrapper: bool,
}

#[cfg(windows)]
mod win_impl {
    use super::*;

    const ENVIRONMENTS: [(HKEY, &str); 3] = [
        (HKEY_CURRENT_USER, r"Software\ROBLOX Corporation\Environments\roblox-player"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\ROBLOX Corporation\Environments\roblox-player"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\ROBLOX Corporation\Environments\roblox-player"),
    ];

    // Roblox's registry can still name a version folder its updater deleted.
    pub fn find() -> Result<ClientExe> {
        let own = ENVIRONMENTS.into_iter().filter_map(|(root, key)| reg_string(root, key, Some("clientExe")).map(unquote));
        let named = ENVIRONMENTS
            .into_iter()
            .filter_map(|(root, key)| reg_string(root, key, Some("version")))
            .flat_map(|v| versions_dirs().into_iter().map(move |d| d.join(&v).join(PLAYER)));
        let path = handlers()
            .filter(|p| !is_roblox(p))
            // Bootstrappers point clientExe at their own copy.
            .chain(roblox_own())
            .chain(own)
            .chain(handlers())
            .chain(named)
            // Roblox may record the path a client ran from, which can be our modded copy.
            .find(|p| p.is_file() && !in_store(p) && !crate::mods::is_ours(p))
            .or_else(|| newest(versions_dirs().iter().flat_map(|d| players_in(d)).filter(|(p, _)| !in_store(p))));
        let path = path.ok_or_else(|| {
            log::warn!("no Roblox client: none in the registry (clientExe, roblox-player handler, version) or under {} (Store builds excluded)", versions_dirs().iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("; "));
            AppError::Invalid(tr!(
                "Roblox isn't installed. Install it from roblox.com, then try again. (The Microsoft Store version can't be used: install the one from roblox.com.)"
            ))
        })?;
        Ok(ClientExe { bootstrapper: !is_player(&path), path })
    }

    fn handler_commands() -> impl Iterator<Item = String> {
        [
            (HKEY_CURRENT_USER, r"Software\Classes\roblox-player\shell\open\command"),
            (HKEY_CLASSES_ROOT, r"roblox-player\shell\open\command"),
        ]
        .into_iter()
        .filter_map(|(root, key)| reg_string(root, key, None))
    }

    fn all_handlers() -> impl Iterator<Item = PathBuf> {
        handler_commands().filter_map(|c| Some(split_command(&c)?.0)).map(|h| {
            let player = h.with_file_name(PLAYER);
            if is_roblox_launcher(&h) && player.is_file() { player } else { h }
        })
    }

    fn handlers() -> impl Iterator<Item = PathBuf> {
        all_handlers().filter(|p| !is_roalt(p))
    }

    pub fn handler() -> Option<PathBuf> {
        all_handlers().find(|p| p.is_file())
    }

    fn handler_args(exe: &Path) -> Vec<String> {
        handler_commands()
            .filter_map(|c| split_command(&c).filter(|(e, _)| same_path(e, exe)).map(|(_, rest)| args_before_link(&rest)))
            .next()
            .unwrap_or_default()
    }

    pub(super) fn args_before_link(args: &str) -> Vec<String> {
        let words: Vec<&str> = args.split_whitespace().collect();
        match words.iter().position(|w| w.contains("%1")) {
            Some(i) => words[..i].iter().map(|w| (*w).to_owned()).collect(),
            None => Vec::new(),
        }
    }

    pub(super) fn is_roblox_launcher(path: &Path) -> bool {
        path.file_name()
            .is_some_and(|n| ["RobloxPlayerLauncher.exe", "RobloxPlayerInstaller.exe"].iter().any(|r| n.eq_ignore_ascii_case(r)))
    }

    pub fn is_roblox(path: &Path) -> bool {
        is_player(path) || is_roblox_launcher(path)
    }

    pub fn is_roalt(path: &Path) -> bool {
        path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("roalt.exe"))
    }

    pub fn same_path(a: &Path, b: &Path) -> bool {
        a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
    }

    pub fn roblox_own() -> Option<PathBuf> {
        let own = |p: &Path| p.is_file() && is_player(p) && !in_store(p) && !in_bootstrapper_folder(p) && !crate::mods::is_ours(p);
        ENVIRONMENTS
            .into_iter()
            .filter_map(|(root, key)| reg_string(root, key, Some("clientExe")).map(unquote))
            .find(|p| own(p))
            .or_else(|| newest(versions_dirs().iter().flat_map(|d| players_in(d)).filter(|(p, _)| own(p))))
    }

    // The Microsoft Store build can't be started with a launch URI.
    pub(super) fn in_store(path: &Path) -> bool {
        path.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))
    }

    const BOOTSTRAPPERS: [&str; 4] = ["Bloxstrap", "Fishstrap", "Froststrap", "Voidstrap"];

    pub(crate) fn versions_dirs() -> Vec<PathBuf> {
        let roblox = ["LOCALAPPDATA", "ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(std::env::var_os).map(|d| PathBuf::from(d).join("Roblox"));
        let strap = std::env::var_os("LOCALAPPDATA").into_iter().flat_map(|d| BOOTSTRAPPERS.map(|b| PathBuf::from(&d).join(b)));
        roblox.chain(strap).map(|d| d.join("Versions")).collect()
    }

    pub fn installed_build(version: &str) -> Option<PathBuf> {
        let mut dirs = versions_dirs();
        dirs.extend(find().ok().and_then(|e| versions_dir_of(&e.path)));
        build_in(&dirs, version)
    }

    pub(crate) fn versions_dir_of(exe: &Path) -> Option<PathBuf> {
        let dir = exe.parent()?.parent()?;
        dir.file_name()?.eq_ignore_ascii_case("Versions").then(|| dir.to_path_buf())
    }

    pub(super) fn build_in(dirs: &[PathBuf], version: &str) -> Option<PathBuf> {
        dirs.iter().map(|d| d.join(version).join(PLAYER)).find(|p| p.is_file())
    }

    pub(super) fn players_in(dir: &Path) -> Vec<(PathBuf, SystemTime)> {
        let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
        entries
            .filter_map(|e| {
                let exe = e.ok()?.path().join(PLAYER);
                let modified = std::fs::metadata(&exe).ok()?.modified().ok()?;
                Some((exe, modified))
            })
            .collect()
    }

    pub(super) fn newest(found: impl IntoIterator<Item = (PathBuf, SystemTime)>) -> Option<PathBuf> {
        found.into_iter().max_by_key(|(_, t)| *t).map(|(p, _)| p)
    }

    pub(super) fn unquote(s: String) -> PathBuf {
        PathBuf::from(s.trim().trim_matches('"'))
    }

    pub fn start_with_turbo(
        exe: &ClientExe,
        uri: &Secret,
        extra: &[String],
        turbo: Option<&aerozine::TurboConfig>,
        eco_alt: bool,
    ) -> Result<(u32, u64)> {
        if let Some(turbo) = turbo
            && !exe.bootstrapper
        {
            let spawned = aerozine::spawn::launch(&exe.path, uri.expose(), extra, turbo, eco_alt)
                .map_err(|why| AppError::Internal(tr!("Could not start Roblox: {why}", why = why)))?;
            let started = if spawned.start_time > 0 {
                spawned.start_time.saturating_sub(116_444_736_000_000_000) / 10_000_000
            } else {
                crate::instances::process::start_time(spawned.pid).unwrap_or(crate::instances::process::UNREAD_START)
            };
            return Ok((spawned.pid, started));
        }
        let dir = exe.path.parent().ok_or_else(|| AppError::Internal(tr!("Roblox's folder is unknown.")))?;
        let mut cmd = Command::new(&exe.path);
        if exe.bootstrapper {
            for a in handler_args(&exe.path) {
                cmd.raw_arg(a);
            }
        }
        cmd.raw_arg(uri.expose());
        for a in extra {
            cmd.raw_arg(a);
        }
        let child = cmd
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AppError::Internal(tr!("Could not start Roblox: {why}", why = e)))?;
        let started = crate::instances::process::start_time(child.id()).unwrap_or_else(|| {
            log::warn!("Roblox client pid {} start time unreadable; tracking it without one", child.id());
            crate::instances::process::UNREAD_START
        });
        Ok((child.id(), started))
    }

    pub(crate) fn split_command(command: &str) -> Option<(PathBuf, String)> {
        let command = command.trim();
        let (exe, rest) = match command.strip_prefix('"') {
            Some(rest) => rest.split_once('"')?,
            None => match command.to_ascii_lowercase().find(".exe") {
                Some(i) => command.split_at(i + 4),
                None => command.split_once(char::is_whitespace).unwrap_or((command, "")),
            },
        };
        (!exe.is_empty()).then(|| (PathBuf::from(exe), rest.trim().to_owned()))
    }

    pub fn managed_by_bootstrapper(exe: &ClientExe) -> bool {
        let handler = handlers().find(|p| p.is_file());
        exe.bootstrapper || in_bootstrapper_folder(&exe.path) || handler.is_some_and(|h| !is_player(&h))
    }

    pub fn channel() -> Option<String> {
        let c = reg_string(HKEY_CURRENT_USER, r"SOFTWARE\ROBLOX Corporation\Environments\RobloxPlayer\Channel", Some("www.roblox.com"))?;
        let usable = !c.is_empty() && !c.eq_ignore_ascii_case("production") && !c.eq_ignore_ascii_case("live");
        (usable && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')).then_some(c)
    }

    // Bloxstrap's PlayerState.json has the version at the top, Fishstrap's RobloxState.json under Player.
    pub(super) fn state_version(json: &str) -> Option<String> {
        let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
        let version = v.get("VersionGuid").or_else(|| v.get("Player")?.get("VersionGuid"))?;
        version.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
    }

    pub fn bootstrapper_version(exe: &ClientExe) -> Option<String> {
        if !exe.bootstrapper {
            return None;
        }
        let dir = exe.path.parent()?;
        ["PlayerState.json", "RobloxState.json"].iter().find_map(|f| state_version(&std::fs::read_to_string(dir.join(f)).ok()?))
    }

    pub(super) fn in_bootstrapper_folder(path: &Path) -> bool {
        path.components().any(|c| BOOTSTRAPPERS.iter().any(|b| c.as_os_str().eq_ignore_ascii_case(b)))
    }

    pub(super) fn is_player(path: &Path) -> bool {
        path.file_name().is_some_and(|n| n.eq_ignore_ascii_case(PLAYER))
    }

    pub(crate) fn reg_string(root: HKEY, key: &str, value: Option<&str>) -> Option<String> {
        let s = reg_text(root, key, value, RRF_RT_REG_SZ)?;
        Some(s.trim_end_matches('\0').to_owned()).filter(|s| !s.is_empty())
    }

    pub(crate) fn reg_multi(root: HKEY, key: &str, value: &str) -> Option<Vec<String>> {
        Some(reg_text(root, key, Some(value), RRF_RT_REG_MULTI_SZ)?.split('\0').filter(|s| !s.is_empty()).map(str::to_owned).collect())
    }

    fn reg_text(root: HKEY, key: &str, value: Option<&str>, kind: REG_ROUTINE_FLAGS) -> Option<String> {
        let (key, value) = (HSTRING::from(key), value.map(HSTRING::from));
        let name = value.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
        let mut len = 0u32;
        // SAFETY: `key` and `name` are live NUL-terminated strings; this call only writes `len`.
        unsafe { RegGetValueW(root, &key, name, kind, None, None, Some(&mut len)) }.ok().ok()?;
        let mut buf = vec![0u16; (len as usize).div_ceil(2) + 1];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: `buf` holds at least `len` bytes, the most the call writes.
        unsafe { RegGetValueW(root, &key, name, kind, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) }
            .ok()
            .ok()?;
        buf.truncate(len as usize / 2);
        Some(String::from_utf16_lossy(&buf))
    }

    pub(crate) fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
        let (mut data, mut len) = (0u32, 4u32);
        unsafe { RegGetValueW(root, &HSTRING::from(key), &HSTRING::from(value), RRF_RT_REG_DWORD, None, Some((&raw mut data).cast()), Some(&mut len)) }
            .ok()
            .ok()?;
        Some(data)
    }

    pub(crate) fn set_dword(key: &str, value: &str, data: u32) -> windows::core::Result<()> {
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(value), REG_DWORD.0, Some((&raw const data).cast()), 4) }.ok()
    }

    pub(crate) fn set_string(key: &str, value: &str, data: &str) -> windows::core::Result<()> {
        let data: Vec<u16> = data.encode_utf16().chain([0]).collect();
        // SAFETY: `key`, `value` and `data` are live NUL-terminated wide strings; `data` is `data.len() * 2` bytes.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(value), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) }.ok()
    }

    pub(crate) fn delete_value(key: &str, value: &str) -> windows::core::Result<()> {
        // SAFETY: `key` and `value` are live NUL-terminated wide strings.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(value)) }.ok()
    }

    pub(crate) fn reg_key_exists(root: HKEY, key: &str) -> bool {
        let mut h = HKEY::default();
        // SAFETY: `key` is a live NUL-terminated string; the call only writes `h`.
        if unsafe { RegOpenKeyExW(root, &HSTRING::from(key), None, KEY_READ, &mut h) }.is_err() {
            return false;
        }
        // SAFETY: `h` was just opened above and is closed once.
        let _ = unsafe { RegCloseKey(h) };
        true
    }
}

#[cfg(windows)]
pub use win_impl::*;

#[cfg(target_os = "macos")]
mod mac_impl {
    use super::*;

    fn app_roots() -> Vec<PathBuf> {
        let mut dirs = vec![PathBuf::from("/Applications")];
        if let Some(h) = crate::platform::home_dir() {
            dirs.push(h.join("Applications"));
        }
        dirs
    }

    fn player_in_bundle(app: &Path) -> Option<PathBuf> {
        for bin in ["RobloxPlayer", "Roblox"] {
            let p = app.join("Contents").join("MacOS").join(bin);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    pub fn app_bundle_of(exe: &Path) -> Option<PathBuf> {
        let macos = exe.parent()?;
        let contents = macos.parent()?;
        let app = contents.parent()?;
        app.extension().is_some_and(|e| e.eq_ignore_ascii_case("app")).then(|| app.to_path_buf())
    }

    pub fn roblox_own() -> Option<PathBuf> {
        app_roots()
            .into_iter()
            .flat_map(|d| [d.join("Roblox.app"), d.join("RobloxPlayer.app")])
            .find_map(|app| player_in_bundle(&app))
    }

    pub fn find() -> Result<ClientExe> {
        if let Some(path) = roblox_own() {
            return Ok(ClientExe { path, bootstrapper: false });
        }
        Err(AppError::Invalid(tr!(
            "Roblox isn't installed. Install it from roblox.com, then try again. (The Microsoft Store version can't be used: install the one from roblox.com.)"
        )))
    }

    pub fn handler() -> Option<PathBuf> {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::{NSString, NSURL};
        let url = NSURL::URLWithString(&NSString::from_str("roblox-player:1"))?;
        let app_url = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&url)?;
        let path = app_url.path()?.to_string();
        let pb = PathBuf::from(path);
        player_in_bundle(&pb).or(Some(pb))
    }

    pub fn is_roalt(path: &Path) -> bool {
        let s = path.to_string_lossy().to_ascii_lowercase();
        s.contains("roalt.app") || path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("roalt"))
    }

    pub fn managed_by_bootstrapper(exe: &ClientExe) -> bool {
        exe.bootstrapper
    }

    pub fn channel() -> Option<String> {
        let plist_path = crate::platform::home_dir()?.join("Library/Preferences/com.roblox.RobloxPlayer.plist");
        let val = plist::Value::from_file(plist_path).ok()?;
        let c = val.as_dictionary()?.get("Channel")?.as_string()?;
        let usable = !c.is_empty() && !c.eq_ignore_ascii_case("production") && !c.eq_ignore_ascii_case("live");
        (usable && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')).then(|| c.to_owned())
    }

    pub fn bootstrapper_version(_exe: &ClientExe) -> Option<String> {
        None
    }

    pub fn installed_build(version: &str) -> Option<PathBuf> {
        let exe = roblox_own()?;
        let cur = bundle_version(&exe)?;
        cur.eq_ignore_ascii_case(version).then_some(exe)
    }

    pub(crate) fn bundle_version(exe: &Path) -> Option<String> {
        let info = plist::Value::from_file(app_bundle_of(exe)?.join("Contents/Info.plist")).ok()?;
        let version = info.as_dictionary()?.get("CFBundleShortVersionString")?.as_string()?.trim();
        crate::launcher::update::is_live_version(version).then(|| version.to_owned())
    }

    pub(crate) fn versions_dirs() -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn start(exe: &ClientExe, uri: &Secret, extra: &[String]) -> Result<(u32, u64)> {
        // Unlink Roblox's POSIX singleton semaphore before spawning when multi-instance is active.
        crate::instances::multi::prepare_macos_launch();
        let dir = exe.path.parent().ok_or_else(|| AppError::Internal(tr!("Roblox's folder is unknown.")))?;
        let mut child = Command::new(&exe.path)
            .arg("-protocolString")
            .arg(uri.expose())
            .args(extra)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| AppError::Internal(tr!("Could not start Roblox: {why}", why = e)))?;
        let pid = child.id();
        let started = crate::instances::process::start_time(pid).unwrap_or_else(|| {
            log::warn!("Roblox client pid {pid} start time unreadable; tracking it without one");
            crate::instances::process::UNREAD_START
        });
        std::thread::spawn(move || child.wait());
        Ok((pid, started))
    }

    pub fn start_with_turbo(
        exe: &ClientExe,
        uri: &Secret,
        extra: &[String],
        _turbo: Option<&aerozine::TurboConfig>,
        _eco_alt: bool,
    ) -> Result<(u32, u64)> {
        start(exe, uri, extra)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn reads_the_version_roblox_ships_in_its_bundle() {
            let dir = std::env::temp_dir().join(format!("roalt-bundle-{}", uuid::Uuid::new_v4()));
            let exe = dir.join("Roblox.app/Contents/MacOS/RobloxPlayer");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, b"").unwrap();
            assert_eq!(player_in_bundle(&dir.join("Roblox.app")), Some(exe.clone()));
            assert_eq!(bundle_version(&exe), None, "no Info.plist");
            let mut info = plist::Dictionary::new();
            info.insert("CFBundleShortVersionString".into(), "0.751.0.7511587".into());
            info.insert("CFBundleVersion".into(), "7511587".into());
            plist::Value::Dictionary(info).to_file_xml(dir.join("Roblox.app/Contents/Info.plist")).unwrap();
            assert_eq!(bundle_version(&exe).as_deref(), Some("0.751.0.7511587"));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac_impl::*;

#[cfg(target_os = "linux")]
#[path = "client_linux.rs"]
mod linux_impl;
#[cfg(target_os = "linux")]
pub use linux_impl::*;

#[cfg(all(test, windows))]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn reads_a_bootstrappers_version() {
        assert_eq!(state_version(r#"{"VersionGuid":"version-abc"}"#).as_deref(), Some("version-abc"), "Bloxstrap");
        assert_eq!(state_version(r#"{"Player":{"VersionGuid":"version-abc"},"Studio":{}}"#).as_deref(), Some("version-abc"), "Fishstrap");
        assert_eq!(state_version(r#"{"VersionGuid":""}"#), None);
        assert_eq!(state_version("not json"), None);
    }
    #[test]
    fn handler_command_lines() {
        let exe = |c: &str| split_command(c).map(|(p, _)| p.to_string_lossy().into_owned());
        let roblox = r"C:\Users\you\AppData\Local\Roblox\Versions\version-9ac8595712b447a7\RobloxPlayerBeta.exe";
        assert_eq!(exe(&format!("\"{roblox}\" %1")).as_deref(), Some(roblox));
        let bloxstrap = r"C:\Users\you\AppData\Local\Bloxstrap\Bloxstrap.exe";
        assert_eq!(exe(&format!("  \"{bloxstrap}\" -player \"%1\"")).as_deref(), Some(bloxstrap));
        let fishstrap = r"C:\Program Files\Fishstrap\Fishstrap.EXE";
        assert_eq!(exe(&format!("{fishstrap} -player %1")).as_deref(), Some(fishstrap));
        assert_eq!(exe(r"C:\x\launcher %1").as_deref(), Some(r"C:\x\launcher"));
        for bad in ["", "   ", "\"", "\"\" %1", "\"C:\\no-closing-quote.exe %1"] {
            assert_eq!(exe(bad), None, "{bad}");
        }

        assert!(is_player(Path::new(roblox)) && is_player(Path::new(r"D:\robloxplayerbeta.EXE")));
        assert!(!is_player(Path::new(bloxstrap)) && !is_player(Path::new(r"C:\RobloxPlayerInstaller.exe")));

        assert!(in_bootstrapper_folder(Path::new(r"C:\Users\you\AppData\Local\Bloxstrap\Versions\version-9ac8595712b447a7\RobloxPlayerBeta.exe")));
        assert!(in_bootstrapper_folder(Path::new(r"D:\FISHSTRAP\Versions\x\RobloxPlayerBeta.exe")));
        assert!(in_bootstrapper_folder(Path::new(r"C:\Users\you\AppData\Local\Froststrap\Versions\x\RobloxPlayerBeta.exe")));
        assert!(in_bootstrapper_folder(Path::new(r"C:\Users\you\AppData\Local\Voidstrap\Versions\x\RobloxPlayerBeta.exe")));
        assert!(!in_bootstrapper_folder(Path::new(roblox)));
    }

    #[test]
    fn a_bootstrappers_own_arguments_go_before_the_link() {
        let args = |c: &str| split_command(c).map(|(_, rest)| args_before_link(&rest)).unwrap_or_default();
        assert_eq!(args(r#""C:\B\Bloxstrap.exe" -player "%1""#), ["-player"]);
        assert_eq!(args(r"C:\F\Fishstrap.exe -player %1"), ["-player"]);
        assert!(args(r#""C:\R\RobloxPlayerBeta.exe" %1"#).is_empty());
        assert!(args(r#""C:\X\x.exe" -a -b"#).is_empty(), "no %1: nothing");

        let roalt = Path::new(r"C:\Users\you\AppData\Local\Programs\RoALT\RoALT.exe");
        assert!(is_roalt(roalt) && is_roalt(Path::new(r"D:\target\release\roalt.exe")));
        assert!(!is_roblox(roalt) && is_roblox(Path::new(r"C:\R\RobloxPlayerBeta.exe")) && is_roblox(Path::new(r"C:\R\RobloxPlayerLauncher.exe")));
        assert!(!is_roalt(Path::new(r"C:\B\Bloxstrap.exe")) && !is_roblox(Path::new(r"C:\B\Bloxstrap.exe")));
        assert!(same_path(Path::new(r"C:\B\BLOXSTRAP.exe"), Path::new(r"c:\b\Bloxstrap.EXE")));
    }

    #[test]
    fn picks_the_newest_client_and_trims_quotes() {
        let t = |s: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(s);
        let found = vec![(PathBuf::from("old"), t(10)), (PathBuf::from("new"), t(30)), (PathBuf::from("mid"), t(20))];
        assert_eq!(newest(found), Some(PathBuf::from("new")));
        assert_eq!(newest(Vec::new()), None);
        let exe = r"C:\R\RobloxPlayerBeta.exe";
        assert_eq!(unquote(format!(" \"{exe}\" ")), PathBuf::from(exe));
        assert_eq!(unquote(exe.into()), PathBuf::from(exe));

        assert!(is_roblox_launcher(Path::new(r"C:\R\Versions\v\RobloxPlayerLauncher.exe")));
        assert!(is_roblox_launcher(Path::new(r"C:\R\Versions\v\robloxplayerinstaller.EXE")));
        assert!(!is_roblox_launcher(Path::new(r"C:\B\Bloxstrap.exe")) && !is_roblox_launcher(Path::new(exe)));
        assert!(in_store(Path::new(r"C:\Program Files\WindowsApps\ROBLOXCORPORATION.ROBLOX_2.6_x64\Windows10Universal.exe")));
        assert!(!in_store(Path::new(exe)));
    }

    #[test]
    fn finds_clients_in_a_versions_folder() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        for v in ["version-a", "version-b", "not-a-client"] {
            std::fs::create_dir_all(dir.join(v)).unwrap();
        }
        std::fs::write(dir.join("version-a").join(PLAYER), b"").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(dir.join("version-b").join(PLAYER), b"").unwrap();
        let found = players_in(&dir);
        let dirs = [dir.join("missing"), dir.clone()];
        let (a, none) = (build_in(&dirs, "version-a"), build_in(&dirs, "not-a-client"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found.len(), 2, "the folder without a client is skipped");
        assert_eq!(newest(found), Some(dir.join("version-b").join(PLAYER)));
        assert!(players_in(&dir.join("missing")).is_empty());
        assert_eq!(a, Some(dir.join("version-a").join(PLAYER)));
        assert_eq!(none, None);
    }

    #[test]
    fn missing_registry_values_are_none() {
        assert_eq!(reg_string(HKEY_CURRENT_USER, r"Software\RoALT-test-no-such-key", None), None);
        assert!(reg_key_exists(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion"));
        assert!(!reg_key_exists(HKEY_LOCAL_MACHINE, r"SOFTWARE\RoALT-test-no-such-key"));
        assert_eq!(reg_string(HKEY_CURRENT_USER, r"Software\Classes", Some("RoALT-test-no-such-value")), None);
    }

    #[test]
    fn start_passes_the_raw_argument_in_the_exe_folder() {
        let system = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        let exe = ClientExe { path: system.join(r"System32\cmd.exe"), bootstrapper: true };
        let out = std::env::temp_dir().join(format!("roalt-test-{}.txt", uuid::Uuid::new_v4()));
        let arg = Secret::new(format!("/c cd > \"{}\" & ping -n", out.display()));

        let (pid, started) = start_with_turbo(&exe, &arg, &["2".into(), "127.0.0.1".into(), ">nul".into()], None, false).unwrap();
        assert!(pid > 0 && started > 0);
        let deadline = Instant::now() + Duration::from_secs(10);
        let written = loop {
            match std::fs::read_to_string(&out) {
                Ok(s) if s.ends_with('\n') => break s,
                _ if Instant::now() > deadline => panic!("cmd.exe never wrote {}", out.display()),
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        };
        let _ = std::fs::remove_file(&out);
        assert!(written.trim().eq_ignore_ascii_case(&system.join("System32").to_string_lossy()), "{written}");

        let missing = ClientExe { path: system.join(r"System32\roalt-no-such.exe"), bootstrapper: false };
        assert!(matches!(start_with_turbo(&missing, &arg, &[], None, false), Err(AppError::Internal(_))));
    }
}
