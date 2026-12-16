//! Central OS abstraction seam for RoALT (Windows + macOS + Linux).
//! Subsystem-specific code lives next to its subsystem; shared host primitives live here.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::model::{MacPermissions, PlatformCaps, PlatformOs};

pub fn caps() -> PlatformCaps {
    #[cfg(windows)]
    {
        PlatformCaps {
            os: PlatformOs::Windows,
            multi_instance: true,
            live_previews: true,
            overlay_thumbs: true,
            window_control: true,
            window_min_resize: true,
            anti_afk: true,
            remote_input: true,
            cpu_hard_cap: true,
            eco_mode: true,
            core_affinity: true,
            memory_trim: true,
            per_client_mute: true,
            frame_timing: true,
            gpu_lanes: true,
            bandwidth_limit: true,
            mods: true,
            ram_import: true,
            os_biometric: true,
            os_keyring: true,
            spend_lock_strict: true,
            desktop_shortcuts: true,
            jump_list: true,
            system_shutdown: true,
            boot_checks: true,
            launch_card: true,
            global_hotkeys: true,
        }
    }
    #[cfg(target_os = "macos")]
    {
        PlatformCaps {
            os: PlatformOs::Macos,
            multi_instance: true,
            live_previews: true,
            overlay_thumbs: false,
            window_control: true,
            window_min_resize: false,
            anti_afk: true,
            remote_input: true,
            cpu_hard_cap: false,
            eco_mode: true,
            core_affinity: false,
            memory_trim: false,
            per_client_mute: false,
            frame_timing: false,
            gpu_lanes: false,
            bandwidth_limit: false,
            mods: false,
            ram_import: false,
            os_biometric: true,
            os_keyring: true,
            spend_lock_strict: false,
            desktop_shortcuts: true,
            jump_list: false,
            system_shutdown: true,
            boot_checks: false,
            launch_card: false,
            global_hotkeys: true,
        }
    }
    #[cfg(target_os = "linux")]
    {
        let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        // Hyprland and Sway report the process inside the sandbox, so their windows can't be matched to clients.
        let windows = set("DISPLAY") && !set("HYPRLAND_INSTANCE_SIGNATURE") && !set("SWAYSOCK");
        let wayland = set("WAYLAND_DISPLAY");
        PlatformCaps {
            os: PlatformOs::Linux,
            multi_instance: true,
            live_previews: windows,
            overlay_thumbs: false,
            window_control: windows,
            window_min_resize: false,
            anti_afk: windows,
            remote_input: windows,
            cpu_hard_cap: false,
            eco_mode: true,
            core_affinity: true,
            memory_trim: false,
            per_client_mute: true,
            frame_timing: false,
            gpu_lanes: false,
            bandwidth_limit: false,
            mods: false,
            ram_import: false,
            os_biometric: false,
            os_keyring: crate::vault::os_keyring_available(),
            spend_lock_strict: false,
            desktop_shortcuts: true,
            jump_list: false,
            system_shutdown: true,
            boot_checks: false,
            launch_card: false,
            global_hotkeys: !wayland,
        }
    }
}

pub fn default_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("RoALT")
    }
    #[cfg(target_os = "macos")]
    {
        home_dir()
            .map(|h| h.join("Library").join("Application Support"))
            .unwrap_or_else(std::env::temp_dir)
            .join("RoALT")
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| home_dir().map(|h| h.join(".local").join("share")))
            .unwrap_or_else(std::env::temp_dir)
            .join("roalt")
    }
}

#[cfg(unix)]
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from)
}

pub fn restrict_path(path: &Path, is_dir: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
        let user = std::env::var("USERNAME").unwrap_or_default();
        let flags = if is_dir { "(OI)(CI)F" } else { "F" };
        let done = std::process::Command::new(root.join(r"System32\icacls.exe"))
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:{flags}"), &format!("*S-1-5-18:{flags}"), &format!("*S-1-5-32-544:{flags}")])
            .creation_flags(0x0800_0000)
            .output();
        match done {
            Ok(o) if o.status.success() => {}
            Ok(o) => log::warn!("could not restrict {}: icacls exit {:?}", path.display(), o.status.code()),
            Err(e) => log::warn!("could not restrict {}: {e}", path.display()),
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if is_dir { 0o700 } else { 0o600 };
        if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
            log::warn!("could not restrict {}: {e}", path.display());
        }
    }
}

pub fn alert_error(message: &str) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        // SAFETY: a plain modal message box with no owner window.
        unsafe { MessageBoxW(None, &windows::core::HSTRING::from(message), windows::core::w!("RoALT"), MB_ICONERROR | MB_OK) };
    }
    #[cfg(target_os = "macos")]
    {
        macos_alert(message, true, false);
    }
    #[cfg(target_os = "linux")]
    {
        linux_alert(message, false);
    }
}

pub fn confirm_warning(message: &str) -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_YESNO, MessageBoxW};
        // SAFETY: a plain modal message box with no owner window.
        unsafe { MessageBoxW(None, &windows::core::HSTRING::from(message), windows::core::w!("RoALT"), MB_ICONWARNING | MB_YESNO) == IDYES }
    }
    #[cfg(target_os = "macos")]
    {
        macos_alert(message, false, true)
    }
    #[cfg(target_os = "linux")]
    {
        linux_alert(message, true)
    }
}

pub fn self_exe() -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(image) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file()) {
        return Ok(image);
    }
    std::env::current_exe()
}

// GNOME has no tray of its own: the icon only shows when an extension provides this service.
#[cfg(target_os = "linux")]
pub fn tray_visible() -> bool {
    let watcher = async {
        let conn = zbus::Connection::session().await?;
        zbus::fdo::DBusProxy::new(&conn).await?.name_has_owner("org.kde.StatusNotifierWatcher".try_into()?).await.map_err(zbus::Error::from)
    };
    tauri::async_runtime::block_on(async { tokio::time::timeout(std::time::Duration::from_secs(1), watcher).await })
        .is_ok_and(|r: zbus::Result<bool>| r.unwrap_or(false))
}

#[cfg(not(target_os = "linux"))]
pub fn tray_visible() -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn host_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    for (name, value) in host_env(std::env::vars_os().collect()) {
        match value {
            Some(v) => cmd.env(name, v),
            None => cmd.env_remove(name),
        };
    }
    cmd
}

#[cfg(target_os = "linux")]
type EnvVar<T> = (std::ffi::OsString, T);

#[cfg(target_os = "linux")]
fn host_env(vars: Vec<EnvVar<std::ffi::OsString>>) -> Vec<EnvVar<Option<std::ffi::OsString>>> {
    const SET_BY_ROALT: [(&str, &str); 4] = [
        ("ROALT_SET_GDK_BACKEND", "GDK_BACKEND"),
        ("ROALT_SET_WEBKIT_DMABUF", "WEBKIT_DISABLE_DMABUF_RENDERER"),
        ("ROALT_SET_WEBKIT_COMPOSITING", "WEBKIT_DISABLE_COMPOSITING_MODE"),
        ("ROALT_SET_LIBGL_SW", "LIBGL_ALWAYS_SOFTWARE"),
    ];
    const SET_BY_APPIMAGE: [&str; 6] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "GDK_BACKEND", "GTK_THEME"];
    let has = |name: &str| vars.iter().any(|(n, _)| n == name);
    let mut gone: Vec<&str> = SET_BY_ROALT.into_iter().filter(|(mark, _)| has(mark)).flat_map(|(mark, name)| [mark, name]).collect();
    let image = vars.iter().find(|(n, v)| n == "APPDIR" && !v.is_empty()).map(|(_, v)| PathBuf::from(v));
    if image.is_some() {
        gone.extend(SET_BY_APPIMAGE);
    }
    let mut out = Vec::new();
    for (name, value) in &vars {
        if gone.iter().any(|g| name == g) {
            out.push((name.clone(), None));
            continue;
        }
        let Some(image) = &image else { continue };
        let parts: Vec<PathBuf> = std::env::split_paths(value).collect();
        let kept: Vec<&PathBuf> = parts.iter().filter(|p| !p.starts_with(image)).collect();
        if kept.len() == parts.len() {
            continue;
        }
        let left = std::env::join_paths(kept).ok().filter(|v| !v.is_empty());
        out.push((name.clone(), left));
    }
    out
}

#[cfg(target_os = "linux")]
fn linux_alert(message: &str, confirm: bool) -> bool {
    let zenity = if confirm {
        host_command("zenity").args(["--question", "--title=RoALT", "--no-markup", "--text", message]).status()
    } else {
        host_command("zenity").args(["--error", "--title=RoALT", "--no-markup", "--text", message]).status()
    };
    if let Ok(s) = zenity {
        return s.success();
    }
    let kdialog = if confirm {
        host_command("kdialog").args(["--title", "RoALT", "--warningyesno", message]).status()
    } else {
        host_command("kdialog").args(["--title", "RoALT", "--error", message]).status()
    };
    if let Ok(s) = kdialog {
        return s.success();
    }
    log::error!("RoALT alert: {message}");
    false
}

#[cfg(target_os = "macos")]
fn macos_alert(message: &str, critical: bool, confirm: bool) -> bool {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle};
    use objc2_foundation::NSString;

    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("alert (non-main thread): {message}");
        return false;
    };
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(if critical { NSAlertStyle::Critical } else { NSAlertStyle::Warning });
    alert.setMessageText(&NSString::from_str("RoALT"));
    alert.setInformativeText(&NSString::from_str(message));
    if confirm {
        alert.addButtonWithTitle(&NSString::from_str("Yes"));
        alert.addButtonWithTitle(&NSString::from_str("No"));
    } else {
        alert.addButtonWithTitle(&NSString::from_str("OK"));
    }
    alert.runModal() == NSAlertFirstButtonReturn
}

pub fn system_language() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
        let mut buf = [0u16; 85];
        let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0) };
        if n == 0 {
            log::debug!("LCIDToLocaleName failed: {}", windows::core::Error::from_thread());
        }
        String::from_utf16_lossy(&buf[..(n.max(1) as usize - 1)])
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSLocale;
        let langs = NSLocale::preferredLanguages();
        langs.firstObject().map(|s| s.to_string()).unwrap_or_default()
    }
    #[cfg(target_os = "linux")]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let trimmed = val.trim();
                if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("C") && !trimmed.eq_ignore_ascii_case("POSIX") && !trimmed.starts_with("C.") {
                    return trimmed.split(['.', '@']).next().unwrap_or("").to_owned();
                }
            }
        }
        String::new()
    }
}

pub fn local_now() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime only fills the SYSTEMTIME it returns.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(unix)]
    {
        // SAFETY: `localtime_r` writes into our stack-allocated `libc::tm`.
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&now, &mut tm).is_null() {
                return (1970, 1, 1, 0, 0, 0);
            }
            (
                (tm.tm_year + 1900).max(0) as u16,
                (tm.tm_mon + 1).clamp(1, 12) as u16,
                tm.tm_mday.clamp(1, 31) as u16,
                tm.tm_hour.clamp(0, 23) as u16,
                tm.tm_min.clamp(0, 59) as u16,
                tm.tm_sec.clamp(0, 59) as u16,
            )
        }
    }
}

pub fn os_version_line() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        let reg = |value| crate::launcher::client::reg_string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", Some(value)).unwrap_or_default();
        format!("{} {} (build {})", reg("ProductName"), reg("DisplayVersion"), reg("CurrentBuildNumber"))
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::NSProcessInfo;
        let info = NSProcessInfo::processInfo();
        format!("macOS {} ({})", info.operatingSystemVersionString(), std::env::consts::ARCH)
    }
    #[cfg(target_os = "linux")]
    {
        let pretty = ["/etc/os-release", "/usr/lib/os-release"].into_iter().find_map(|p| {
            std::fs::read_to_string(p).ok()?.lines().find_map(|l| {
                let v = l.strip_prefix("PRETTY_NAME=")?;
                Some(v.trim().trim_matches('"').to_owned())
            })
        });
        format!("{} ({})", pretty.unwrap_or_else(|| "Linux".into()), std::env::consts::ARCH)
    }
}

pub fn cpu_brand() -> String {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
        crate::launcher::client::reg_string(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", Some("ProcessorNameString")).unwrap_or_default()
    }
    #[cfg(target_os = "macos")]
    {
        sysctl_string(c"machdep.cpu.brand_string").unwrap_or_else(|| format!("Apple Silicon ({})", std::env::consts::ARCH))
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    let k = k.trim();
                    (k == "model name" || k == "Model" || k == "Hardware").then(|| v.trim().to_owned()).filter(|v| !v.is_empty())
                })
            })
            .unwrap_or_else(|| format!("Linux CPU ({})", std::env::consts::ARCH))
    }
}

#[cfg(target_os = "macos")]
pub fn sysctl_string(name: &std::ffi::CStr) -> Option<String> {
    let mut size: libc::size_t = 0;
    // SAFETY: queries buffer length for a NUL-terminated sysctl name.
    if unsafe { libc::sysctlbyname(name.as_ptr(), std::ptr::null_mut(), &mut size, std::ptr::null_mut(), 0) } != 0 || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: `buf` holds `size` bytes as reported above.
    if unsafe { libc::sysctlbyname(name.as_ptr(), buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    buf.truncate(size);
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf).ok().filter(|s| !s.is_empty())
}

pub fn on_ac_power() -> Option<bool> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut p = SYSTEM_POWER_STATUS::default();
        // SAFETY: fills a local struct.
        unsafe { GetSystemPowerStatus(&mut p) }.ok()?;
        match p.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
    #[cfg(target_os = "macos")]
    {
        use std::ffi::c_void;
        use objc2_core_foundation::CFString;
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRelease(cf: *const c_void);
        }
        #[link(name = "IOKit", kind = "framework")]
        unsafe extern "C" {
            fn IOPSCopyPowerSourcesInfo() -> *const c_void;
            fn IOPSGetProvidingPowerSourceType(snapshot: *const c_void) -> *const CFString;
        }
        // SAFETY: `IOPSCopyPowerSourcesInfo` returns a +1 CFTypeRef released below; `IOPSGetProvidingPowerSourceType` returns a borrowed CFString valid while `snap` is live.
        unsafe {
            let snap = IOPSCopyPowerSourcesInfo();
            if snap.is_null() {
                return None;
            }
            let kind = IOPSGetProvidingPowerSourceType(snap);
            let out = (!kind.is_null()).then(|| {
                let s = (*kind).to_string();
                s.contains("AC")
            });
            CFRelease(snap);
            out
        }
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") else {
            return None;
        };
        let mut saw_mains = false;
        for entry in entries.flatten() {
            let p = entry.path();
            if std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim().eq_ignore_ascii_case("Mains")) {
                saw_mains = true;
                if std::fs::read_to_string(p.join("online")).is_ok_and(|v| v.trim() == "1") {
                    return Some(true);
                }
            }
        }
        saw_mains.then_some(false)
    }
}

pub fn open_pinned_read(path: &Path) -> std::io::Result<File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        OpenOptions::new().read(true).share_mode(0x1).open(path)
    }
    #[cfg(not(windows))]
    {
        OpenOptions::new().read(true).open(path)
    }
}

pub fn macos_permissions() -> MacPermissions {
    #[cfg(not(target_os = "macos"))]
    {
        MacPermissions { screen_recording: true, accessibility: true }
    }
    #[cfg(target_os = "macos")]
    {
        MacPermissions {
            screen_recording: screen_recording_granted(),
            accessibility: accessibility_granted(),
        }
    }
}

pub fn request_macos_permission(kind: &str) -> MacPermissions {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = kind;
        macos_permissions()
    }
    #[cfg(target_os = "macos")]
    {
        match kind {
            "screen" | "screenRecording" => {
                request_screen_recording();
                open_system_settings("x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture");
            }
            "accessibility" => {
                request_accessibility();
                open_system_settings("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
            }
            _ => {}
        }
        macos_permissions()
    }
}

#[cfg(target_os = "macos")]
pub fn screen_recording_granted() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    // SAFETY: pure status query with no pointer parameters.
    unsafe { CGPreflightScreenCaptureAccess() }
}

#[cfg(target_os = "macos")]
fn request_screen_recording() {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGRequestScreenCaptureAccess() -> bool;
    }
    // SAFETY: triggers the OS Screen Recording permission prompt.
    let _ = unsafe { CGRequestScreenCaptureAccess() };
}

#[cfg(target_os = "macos")]
pub fn accessibility_granted() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    // SAFETY: pure status query with no pointer parameters.
    unsafe { AXIsProcessTrusted() }
}

#[cfg(target_os = "macos")]
fn request_accessibility() {
    use std::ffi::c_void;
    use objc2_core_foundation::{
        CFDictionary, CFString, kCFBooleanTrue, kCFTypeDictionaryKeyCallBacks, kCFTypeDictionaryValueCallBacks,
    };
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        static kAXTrustedCheckOptionPrompt: *const CFString;
        fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    }
    // SAFETY: passes a valid CFDictionary { kAXTrustedCheckOptionPrompt: true } to prompt the user.
    unsafe {
        let Some(cf_true) = kCFBooleanTrue else { return };
        if kAXTrustedCheckOptionPrompt.is_null() {
            return;
        }
        let keys = [kAXTrustedCheckOptionPrompt.cast::<c_void>()];
        let vals = [(cf_true as *const objc2_core_foundation::CFBoolean).cast::<c_void>()];
        let dict = CFDictionary::new(
            None,
            keys.as_ptr().cast_mut(),
            vals.as_ptr().cast_mut(),
            1,
            &raw const kCFTypeDictionaryKeyCallBacks,
            &raw const kCFTypeDictionaryValueCallBacks,
        );
        if let Some(d) = dict {
            let _ = AXIsProcessTrustedWithOptions((&*d as *const CFDictionary).cast());
        }
    }
}

#[cfg(target_os = "macos")]
fn open_system_settings(url: &str) {
    let _ = std::process::Command::new("open").arg(url).spawn();
}

/// On macOS, a native Edit menu is required so Cmd+C / Cmd+V / Cmd+X / Cmd+A / Cmd+Z work inside WKWebView inputs.
#[cfg(target_os = "macos")]
pub fn setup_app_menu(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let app_menu = Submenu::with_items(
        app,
        "RoALT",
        true,
        &[
            &PredefinedMenuItem::about(app, None, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::services(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::hide(app, None)?,
            &PredefinedMenuItem::hide_others(app, None)?,
            &PredefinedMenuItem::show_all(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, MENU_QUIT, tr!("Quit RoALT"), true, Some("Cmd+Q"))?,
        ],
    )?;
    let edit_menu = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    let window_menu = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?;
    let menu = Menu::with_items(app, &[&app_menu, &edit_menu, &window_menu])?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, e| {
        if e.id() == MENU_QUIT {
            app.exit(0);
        }
    });
    quit_events::take_over(app);
    Ok(())
}

#[cfg(target_os = "macos")]
const MENU_QUIT: &str = "app-quit";

/// AppKit answers the quit event from the Dock and from logging out with `terminate:`, which ends
/// the process without Tauri's `ExitRequested`.
#[cfg(target_os = "macos")]
mod quit_events {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};
    use objc2_foundation::NSObject;
    use tauri::AppHandle;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and the class has no Drop.
        #[unsafe(super(NSObject))]
        #[name = "RoaltQuitHandler"]
        #[ivars = AppHandle]
        struct QuitHandler;

        impl QuitHandler {
            #[unsafe(method(quit:withReply:))]
            fn quit(&self, _event: &AnyObject, _reply: &AnyObject) {
                self.ivars().exit(0);
            }
        }
    );

    pub fn take_over(app: &AppHandle) {
        let handler = QuitHandler::alloc().set_ivars(app.clone());
        // SAFETY: plain NSObject init; the selector takes the two event descriptors the manager passes.
        // The manager keeps no reference, so the handler is leaked.
        unsafe {
            let handler: Retained<QuitHandler> = msg_send![super(handler), init];
            let manager: Retained<AnyObject> = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
            let _: () = msg_send![
                &*manager,
                setEventHandler: &*handler,
                andSelector: sel!(quit:withReply:),
                forEventClass: u32::from_be_bytes(*b"aevt"),
                andEventID: u32::from_be_bytes(*b"quit"),
            ];
            std::mem::forget(handler);
        }
    }
}

#[cfg(windows)]
pub fn schedule_os_shutdown(secs: u32) -> std::result::Result<(), String> {
    let (code, err) = shutdown_exe(&["/s", "/t", &secs.to_string()]).map_err(|e| e.to_string())?;
    if code != 0 {
        return Err(err);
    }
    Ok(())
}

#[cfg(windows)]
pub fn cancel_os_shutdown() -> std::result::Result<(), String> {
    let (code, err) = shutdown_exe(&["/a"]).map_err(|e| e.to_string())?;
    // 1116: no shutdown was in progress.
    if code != 0 && code != 1116 {
        return Err(err);
    }
    Ok(())
}

#[cfg(windows)]
fn shutdown_exe(args: &[&str]) -> std::io::Result<(i32, String)> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into());
    let out = std::process::Command::new(root.join(r"System32\shutdown.exe")).args(args).creation_flags(0x0800_0000).output()?;
    let text = String::from_utf8_lossy(&out.stderr).trim().to_owned();
    let code = out.status.code().unwrap_or(-1);
    if code != 0 {
        log::warn!("shutdown.exe {} exited {code}: {}", args.join(" "), text.chars().take(300).collect::<String>());
    }
    Ok((code, text))
}

#[cfg(unix)]
static SHUTDOWN_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(target_os = "macos")]
async fn tell_system_events(what: &str) {
    let script = format!(r#"tell application "System Events" to {what}"#);
    let done = tauri::async_runtime::spawn_blocking(move || std::process::Command::new("/usr/bin/osascript").args(["-e", &script]).output()).await;
    match done {
        Ok(Ok(o)) if o.status.success() => {}
        Ok(Ok(o)) => log::warn!("System Events refused {what:?}: {}", String::from_utf8_lossy(&o.stderr).trim()),
        Ok(Err(e)) => log::warn!("System Events {what:?} failed: {e}"),
        Err(e) => log::warn!("System Events {what:?} failed: {e}"),
    }
}

/// On macOS, `shutdown(8)` requires root; use a cancellable timer that invokes System Events shut down as the user.
#[cfg(target_os = "macos")]
pub fn schedule_os_shutdown(secs: u32) -> std::result::Result<(), String> {
    use std::sync::atomic::Ordering;
    let generation = SHUTDOWN_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    tauri::async_runtime::spawn(async move {
        tell_system_events("get name").await;
        tokio::time::sleep(std::time::Duration::from_secs(u64::from(secs))).await;
        if SHUTDOWN_GEN.load(Ordering::Acquire) == generation {
            tell_system_events("shut down").await;
        }
    });
    Ok(())
}

/// On Linux, use a cancellable timer invoking `org.freedesktop.login1` PowerOff (works unprivileged in active sessions) with `systemctl poweroff` fallback.
#[cfg(target_os = "linux")]
pub fn schedule_os_shutdown(secs: u32) -> std::result::Result<(), String> {
    use std::sync::atomic::Ordering;
    let generation = SHUTDOWN_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(u64::from(secs))).await;
        if SHUTDOWN_GEN.load(Ordering::Acquire) != generation {
            return;
        }
        let dbus_ok = async {
            let conn = zbus::Connection::system().await.ok()?;
            conn.call_method(Some("org.freedesktop.login1"), "/org/freedesktop/login1", Some("org.freedesktop.login1.Manager"), "PowerOff", &(false,))
                .await
                .ok()
        }
        .await
        .is_some();
        if !dbus_ok {
            let out = host_command("systemctl").arg("poweroff").output();
            if let Err(e) = out {
                log::warn!("Linux shutdown failed: {e}");
            }
        }
    });
    Ok(())
}

#[cfg(unix)]
pub fn cancel_os_shutdown() -> std::result::Result<(), String> {
    SHUTDOWN_GEN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    Ok(())
}
