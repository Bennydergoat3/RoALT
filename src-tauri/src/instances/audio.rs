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
    use std::process::Stdio;
    use std::time::Duration;

    use super::super::process;
    use crate::platform::host_command;

    use serde_json::Value;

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
        let flag = if mute { "1" } else { "0" };
        let muted = streams_of(&tree, &pactl_list("sink-inputs"), &pactl_list("clients")).into_iter().filter(|stream| {
            host_command("pactl")
                .args(["set-sink-input-mute", &stream.to_string(), flag])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        });
        muted.count() as u32
    }

    fn pactl_list(what: &str) -> Vec<Value> {
        host_command("pactl")
            .args(["--format=json", "list", what])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| serde_json::from_slice(&out.stdout).ok())
            .unwrap_or_default()
    }

    fn number(v: &Value) -> Option<u64> {
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    }

    // A sandboxed client reports its pid inside the sandbox; the sound server adds the real one.
    fn real_pid(item: &Value) -> Option<u32> {
        let props = item.get("properties")?;
        ["pipewire.sec.pid", "application.process.id"].iter().find_map(|k| number(props.get(*k)?)).and_then(|p| u32::try_from(p).ok())
    }

    fn streams_of(tree: &HashSet<u32>, streams: &[Value], clients: &[Value]) -> Vec<u64> {
        let index = |v: &Value| v.get("index").and_then(number);
        streams
            .iter()
            .filter(|s| {
                let owner = s.get("client").and_then(number).and_then(|id| clients.iter().find(|c| index(c) == Some(id)));
                owner.and_then(real_pid).or_else(|| real_pid(s)).is_some_and(|p| tree.contains(&p))
            })
            .filter_map(index)
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_sandboxed_stream_is_matched_by_the_sound_servers_pid() {
            let list = |text: &str| serde_json::from_str::<Vec<Value>>(text).unwrap();
            let streams = list(
                r#"[{"index":7,"client":"40","properties":{"application.process.id":"2"}},
                    {"index":8,"client":"41","properties":{"application.process.id":"2"}},
                    {"index":9,"client":"n/a","properties":{"application.process.id":"900"}}]"#,
            );
            let clients = list(
                r#"[{"index":40,"properties":{"application.process.id":"2","pipewire.sec.pid":"500"}},
                    {"index":41,"properties":{"application.process.id":"2","pipewire.sec.pid":"600"}}]"#,
            );
            assert_eq!(streams_of(&HashSet::from([500]), &streams, &clients), [7]);
            assert_eq!(streams_of(&HashSet::from([2]), &streams, &clients), [0u64; 0]);
            assert_eq!(streams_of(&HashSet::from([900]), &streams, &clients), [9]);
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::set_mute;

#[cfg(not(any(windows, target_os = "linux")))]
pub fn set_mute(_pid: u32, _mute: bool) -> bool {
    false
}
