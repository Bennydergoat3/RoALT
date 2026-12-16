#[cfg(windows)]
use std::path::Path;

#[cfg(windows)]
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
#[cfg(windows)]
use windows::core::HSTRING;

use super::client;
use crate::App;
use crate::error::{AppError, Result};

const SCHEMES: [&str; 2] = ["roblox-player", "roblox"];
#[cfg(windows)]
const BEFORE: &str = "RoALTBefore";
const HOLD: &str = "roblox_links";

pub fn give_back(s: &App) -> bool {
    if s.db.setting_value(HOLD).ok().flatten().is_some()
        && let Err(e) = s.db.set_setting_value(HOLD, None)
    {
        log::debug!("the old Roblox links setting wasn't cleared: {e}");
    }
    let Some(handler) = client::handler().filter(|h| client::is_roalt(h)) else { return false };
    match restore() {
        Ok(()) => {
            log::info!("Roblox links given back: RoALT ({}) no longer opens them", handler.display());
            true
        }
        Err(e) => {
            log::warn!("Roblox links still open RoALT: {e}");
            false
        }
    }
}

#[cfg(windows)]
fn usable(before: Option<String>, exists: impl Fn(&Path) -> bool) -> Option<String> {
    before.filter(|b| client::split_command(b).is_some_and(|(exe, _)| !client::is_roalt(&exe) && exists(&exe)))
}

#[cfg(windows)]
fn restore() -> Result<()> {
    let roblox = client::roblox_own().map(|exe| format!("\"{}\" %1", exe.display()));
    for scheme in SCHEMES {
        let key = format!(r"Software\Classes\{scheme}");
        let before = usable(client::reg_string(HKEY_CURRENT_USER, &key, Some(BEFORE)), Path::is_file);
        let command = before.or_else(|| roblox.clone()).ok_or_else(|| AppError::Invalid(tr!("Roblox isn't installed. Install it from roblox.com, then try again. (The Microsoft Store version can't be used: install the one from roblox.com.)")))?;
        reg_set(&format!(r"{key}\shell\open\command"), &command)?;
    }
    Ok(())
}

#[cfg(windows)]
fn reg_set(key: &str, value: &str) -> Result<()> {
    let key = HSTRING::from(key);
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: `key` and `data` are live NUL-terminated wide strings; `data` is `data.len() * 2` bytes.
    let r = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, windows::core::PCWSTR::null(), REG_SZ.0, Some(data.as_ptr().cast()), (data.len() * 2) as u32) };
    r.ok().map_err(|e| AppError::Internal(tr!("Could not change which program opens Roblox links: {why}", why = e)))
}

#[cfg(target_os = "macos")]
fn restore() -> Result<()> {
    use objc2_core_foundation::CFString;
    #[link(name = "CoreServices", kind = "framework")]
    unsafe extern "C" {
        fn LSSetDefaultHandlerForURLScheme(in_url_scheme: &CFString, in_handler_bundle_id: &CFString) -> i32;
    }
    let bundle = CFString::from_str("com.roblox.RobloxPlayer");
    for scheme in SCHEMES {
        let cf_scheme = CFString::from_str(scheme);
        // SAFETY: valid CFString references passed to CoreServices LaunchServices.
        let status = unsafe { LSSetDefaultHandlerForURLScheme(&cf_scheme, &bundle) };
        if status != 0 {
            return Err(AppError::Internal(tr!("Could not change which program opens Roblox links: {why}", why = format!("OSStatus {status}"))));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn restore() -> Result<()> {
    let exe = client::roblox_own().ok_or_else(|| AppError::Invalid(tr!("Roblox isn't installed. Install it from roblox.com, then try again. (The Microsoft Store version can't be used: install the one from roblox.com.)")))?;
    let desktop_id = if exe.to_string_lossy().to_ascii_lowercase().contains("cordial") { "io.github.luohoa97.Cordial.desktop" } else { "org.vinegarhq.Sober.desktop" };
    for scheme in SCHEMES {
        let status = std::process::Command::new("xdg-mime")
            .args(["default", desktop_id, &format!("x-scheme-handler/{scheme}")])
            .status()
            .map_err(|e| AppError::Internal(tr!("Could not change which program opens Roblox links: {why}", why = e)))?;
        if !status.success() {
            return Err(AppError::Internal(tr!("Could not change which program opens Roblox links: {why}", why = format!("xdg-mime exited with {:?}", status.code()))));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn only_another_programs_handler_that_still_exists_comes_back() {
        let bloxstrap = r#""C:\B\Bloxstrap.exe" -player "%1""#.to_owned();
        assert_eq!(usable(Some(bloxstrap.clone()), |_| true), Some(bloxstrap.clone()));
        assert_eq!(usable(Some(bloxstrap), |_| false), None, "uninstalled since");
        assert_eq!(usable(Some(r#""C:\P\RoALT\RoALT.exe" "%1""#.into()), |_| true), None, "RoALT itself");
        assert_eq!(usable(None, |_| true), None);
    }

    #[cfg(windows)]
    #[test]
    fn writes_the_default_value_in_a_new_key() {
        use windows::Win32::System::Registry::{RegDeleteKeyW, RegDeleteTreeW};
        let root = format!(r"Software\RoALT-test-{}", uuid::Uuid::new_v4());
        let key = format!(r"{root}\shell\open\command");
        reg_set(&key, r#""C:\X\a.exe" %1"#).unwrap();
        let written = client::reg_string(HKEY_CURRENT_USER, &key, None);
        let root = HSTRING::from(root.as_str());
        // SAFETY: a live NUL-terminated string naming only this test's key (its tree, then itself).
        let _ = unsafe { (RegDeleteTreeW(HKEY_CURRENT_USER, &root), RegDeleteKeyW(HKEY_CURRENT_USER, &root)) };
        assert_eq!(written.as_deref(), Some(r#""C:\X\a.exe" %1"#));
    }
}
