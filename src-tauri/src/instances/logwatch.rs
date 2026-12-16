pub use aerozine::log::*;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub fn logs_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Roblox").join("logs"))
    }
    #[cfg(target_os = "macos")]
    {
        crate::platform::home_dir().map(|h| h.join("Library").join("Logs").join("Roblox"))
    }
    #[cfg(target_os = "linux")]
    {
        Some(
            std::env::var_os("ROALT_DATA_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(crate::default_dir)
                .join("logs")
                .join("clients"),
        )
    }
}

const CLEAN_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const CLEAN_BYTES: u64 = 50 << 20;

pub fn stale(files: Vec<(PathBuf, u64, SystemTime)>, now: SystemTime, keep: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    files
        .into_iter()
        .filter(|(p, _, _)| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("log")) && !keep.contains(p))
        .filter(|&(_, len, modified)| len > CLEAN_BYTES || now.duration_since(modified).is_ok_and(|age| age > CLEAN_AGE))
        .map(|(p, len, _)| (p, len))
        .collect()
}

pub fn clean(dir: &Path, keep: &[PathBuf]) -> crate::model::LogsCleaned {
    let files = std::fs::read_dir(dir)
        .inspect_err(|e| log::warn!("could not read the Roblox logs folder to clean it: {e}"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let m = e.metadata().ok().filter(|m| m.is_file())?;
            Some((e.path(), m.len(), m.modified().ok()?))
        })
        .collect();
    let mut done = crate::model::LogsCleaned::default();
    let mut failed = 0;
    for (path, len) in stale(files, SystemTime::now(), keep) {
        if std::fs::remove_file(&path).is_ok() {
            done.files += 1;
            done.bytes += len;
        } else {
            failed += 1;
        }
    }
    if failed > 0 {
        log::debug!("log clean: {failed} files could not be deleted (in use or no permission)");
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("roalt-logwatch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn stale_logs_are_old_or_huge_and_never_live() {
        let now = SystemTime::now();
        let hours = |h: u64| now - Duration::from_secs(h * 3600);
        let f = |name: &str, len: u64, at: SystemTime| (PathBuf::from(name), len, at);
        let live = PathBuf::from(r"L:\live_Player_last.log");
        let files = vec![
            f(r"L:\old_Player_last.log", 10, hours(25)),
            f(r"L:\new_Player_last.log", 10, hours(23)),
            f(r"L:\huge.LOG", CLEAN_BYTES + 1, hours(0)),
            f(r"L:\edge.log", CLEAN_BYTES, hours(0)),
            f(r"L:\old.txt", CLEAN_BYTES + 1, hours(48)),
            f(r"L:\future.log", 10, now + Duration::from_secs(3600)),
            (live.clone(), CLEAN_BYTES + 1, hours(48)),
        ];
        let picked: Vec<_> = stale(files, now, &[live]).into_iter().map(|(p, _)| p.display().to_string()).collect();
        assert_eq!(picked, [r"L:\old_Player_last.log", r"L:\huge.LOG"]);
    }

    #[test]
    fn clean_deletes_only_stale_logs() {
        let dir = temp_dir();
        std::fs::write(dir.join("big.log"), vec![b'x'; CLEAN_BYTES as usize + 1]).unwrap();
        std::fs::write(dir.join("small.log"), b"x").unwrap();
        std::fs::write(dir.join("live.log"), vec![b'x'; CLEAN_BYTES as usize + 1]).unwrap();
        let done = clean(&dir, &[dir.join("live.log")]);
        assert_eq!(done, crate::model::LogsCleaned { files: 1, bytes: CLEAN_BYTES + 1 });
        assert!(!dir.join("big.log").exists() && dir.join("small.log").exists() && dir.join("live.log").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
