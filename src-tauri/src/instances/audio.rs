// Windows may remember a mute for the next session of the same exe: every client gets set, unmuted when the setting is off.

#[cfg(windows)]
mod win {
    use std::time::Duration;

    use windows::Win32::Media::Audio::{
        DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::{Interface, Result};

    // A client can open its audio session a moment after it reaches a game.
    const TRIES: u32 = 5;
    const STEP: Duration = Duration::from_secs(2);

    pub fn set_mute(pid: u32, mute: bool) -> bool {
        for attempt in 1..=TRIES {
            match set_once(pid, mute) {
                Ok(n) if n > 0 => return true,
                Ok(_) => {}
                Err(e) => log::debug!("client {pid}: setting muted: {mute} failed (try {attempt}): {e}"),
            }
            if attempt < TRIES {
                std::thread::sleep(STEP);
            }
        }
        false
    }

    fn set_once(pid: u32, mute: bool) -> Result<u32> {
        // SAFETY: COM on this thread's own multithreaded apartment; every interface is released on drop.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)?
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut muted = 0;
            for d in 0..devices.GetCount()? {
                let sessions = devices.Item(d)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
                for i in 0..sessions.GetCount()? {
                    let session = sessions.GetSession(i)?;
                    if session.cast::<IAudioSessionControl2>()?.GetProcessId().is_ok_and(|p| p == pid) {
                        session.cast::<ISimpleAudioVolume>()?.SetMute(mute, std::ptr::null())?;
                        muted += 1;
                    }
                }
            }
            Ok(muted)
        }
    }
}

#[cfg(windows)]
pub use win::set_mute;

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashSet;
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::super::process;

    const TRIES: u32 = 5;
    const STEP: Duration = Duration::from_secs(2);

    pub fn set_mute(pid: u32, mute: bool) -> bool {
        for attempt in 1..=TRIES {
            if set_once(pid, mute) > 0 {
                return true;
            }
            if attempt < TRIES {
                std::thread::sleep(STEP);
            }
        }
        false
    }

    fn set_once(pid: u32, mute: bool) -> u32 {
        // Match both the root PID and all descendant PIDs (essential for Flatpak/Sober & wrappers).
        let mut tree: HashSet<u32> = HashSet::from([pid]);
        for kid in process::descendants(pid) {
            tree.insert(kid.pid);
        }
        let Ok(out) = Command::new("pactl")
            .args(["--format=json", "list", "sink-inputs"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return 0;
        };
        if !out.status.success() {
            return 0;
        }
        let Ok(list) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else {
            return 0;
        };
        let mut count = 0u32;
        let flag = if mute { "1" } else { "0" };
        for item in list {
            let Some(idx) = item.get("index").and_then(|v| v.as_u64()) else { continue };
            let app_pid = item
                .get("properties")
                .and_then(|p| p.get("application.process.id"))
                .and_then(|v| v.as_str().and_then(|s| s.parse::<u32>().ok()).or_else(|| v.as_u64().map(|n| n as u32)));
            if app_pid.is_some_and(|p| tree.contains(&p)) {
                let ok = Command::new("pactl")
                    .args(["set-sink-input-mute", &idx.to_string(), flag])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success());
                if ok {
                    count += 1;
                }
            }
        }
        count
    }
}

#[cfg(target_os = "linux")]
pub use linux::set_mute;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_mute(_pid: u32, _mute: bool) -> bool {
    false
}
