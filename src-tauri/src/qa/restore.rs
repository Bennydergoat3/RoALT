use std::path::{Path, PathBuf};

use crate::error::{AppError, Result};
use crate::storage::{Db, key_path, snapshot_dir};

const PREQA: &str = "roalt-preqa-v";
const MARKER: &str = "qa-restore.json";

#[derive(Debug, PartialEq)]
pub enum Data {
    Keep,
    Restore(String),
    Fresh,
}

fn stamp() -> String {
    crate::cookie_export::stamp(crate::platform::local_now())
}

fn preqa_version(name: &str) -> Option<(i64, &str)> {
    let (v, rest) = name.strip_prefix(PREQA)?.split_once('-')?;
    let stamp = rest.strip_suffix(".db")?;
    (stamp.len() == 15 && stamp.bytes().all(|b| b.is_ascii_digit() || b == b'-')).then_some((v.parse().ok()?, stamp))
}

fn preqa_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| preqa_version(n).is_some()).collect();
    names.sort_by_key(|n| preqa_version(n).map(|(_, stamp)| stamp.to_owned()));
    names
}

pub fn preqa(dir: &Path) -> Option<(String, i64)> {
    let name = preqa_names(dir).pop()?;
    let (v, _) = preqa_version(&name)?;
    Some((name, v))
}

fn remove_snapshot(path: &Path) {
    for p in [path.to_owned(), key_path(path)] {
        if let Err(e) = std::fs::remove_file(&p)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            log::warn!("QA: {} not deleted: {e}", p.display());
        }
    }
}

pub fn take_preqa(db: &Db) -> Result<()> {
    let made = db.snapshot_as(&format!("{PREQA}{}-{}.db", db.schema_version()?, stamp()))?;
    let dir = made.parent().unwrap_or(Path::new("."));
    for old in preqa_names(dir).into_iter().map(|n| dir.join(n)).filter(|p| *p != made) {
        remove_snapshot(&old);
    }
    log::info!("QA: data saved before joining QA: {}", made.display());
    Ok(())
}

pub fn plan(schema: i64, preqa: Option<(String, i64)>, stable_schema: Option<i64>, start_fresh: bool) -> Option<Data> {
    match preqa {
        Some((_, v)) if v == schema => Some(Data::Keep),
        Some((name, _)) => Some(Data::Restore(name)),
        None if stable_schema == Some(schema) => Some(Data::Keep),
        None => start_fresh.then_some(Data::Fresh),
    }
}

pub fn prepare(db: &Db, data_dir: &Path, data: &Data) -> Result<()> {
    let restore = match data {
        Data::Keep => return Ok(()),
        Data::Restore(name) => Some(name.as_str()),
        Data::Fresh => None,
    };
    let kept = db.snapshot_as(&format!("roalt-qa-left-{}.db", stamp()))?;
    log::info!("QA: the QA build's data is kept in {}", kept.display());
    std::fs::write(data_dir.join(MARKER), serde_json::to_string(&restore).expect("an option of text serializes"))?;
    Ok(())
}

fn source(marker: &Path, db: &Path) -> Result<Option<PathBuf>> {
    let restore: Option<String> = serde_json::from_str(&std::fs::read_to_string(marker)?).map_err(|e| AppError::Internal(e.to_string()))?;
    let Some(name) = restore else { return Ok(None) };
    if preqa_version(&name).is_none() {
        return Err(AppError::Internal(format!("{name} is not a pre-QA snapshot")));
    }
    let from = snapshot_dir(db).join(name);
    if !(from.exists() && key_path(&from).exists()) {
        return Err(AppError::Internal(format!("{} is missing", from.display())));
    }
    Ok(Some(from))
}

fn swap(data_dir: &Path, db_files: &[&str], from: Option<&Path>) -> Result<()> {
    for f in db_files {
        if let Err(e) = std::fs::remove_file(data_dir.join(f))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            return Err(e.into());
        }
    }
    if let Some(from) = from {
        let db = data_dir.join(db_files[0]);
        std::fs::copy(from, &db)?;
        std::fs::copy(key_path(from), key_path(&db))?;
    }
    Ok(())
}

pub fn apply_pending(data_dir: &Path, db_files: &[&str]) -> Result<bool> {
    let marker = data_dir.join(MARKER);
    if !marker.exists() {
        return Ok(false);
    }
    let from = match source(&marker, &data_dir.join(db_files[0])) {
        Ok(from) => from,
        Err(e) => {
            log::error!("QA: data from before QA not restored, the current data stays: {e}");
            std::fs::remove_file(&marker)?;
            return Ok(false);
        }
    };
    swap(data_dir, db_files, from.as_deref())?;
    std::fs::remove_file(&marker)?;
    log::warn!("QA: back on stable, data from before QA is back");
    Ok(from.is_some())
}

pub fn drop_pending(data_dir: &Path) {
    let marker = data_dir.join(MARKER);
    if marker.exists() {
        log::warn!("QA: a QA build is running, so going back to stable didn't happen; its restore note is dropped");
        if let Err(e) = std::fs::remove_file(&marker) {
            log::error!("QA: {} not deleted: {e}", marker.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::update::TempDir;

    const FILES: [&str; 4] = ["roalt.db", "roalt.db-wal", "roalt.db-shm", "roalt.db.key"];

    #[test]
    fn going_back_keeps_restores_or_asks() {
        let snap = || Some(("roalt-preqa-v20-20261215-101010.db".to_owned(), 20));
        assert_eq!(plan(20, snap(), None, false), Some(Data::Keep), "same schema: the data stays");
        assert_eq!(plan(22, snap(), None, false), Some(Data::Restore("roalt-preqa-v20-20261215-101010.db".into())));
        assert_eq!(plan(22, snap(), None, true), Some(Data::Restore("roalt-preqa-v20-20261215-101010.db".into())), "a snapshot beats starting fresh");
        assert_eq!(plan(22, None, None, false), None, "ask first");
        assert_eq!(plan(22, None, None, true), Some(Data::Fresh));
        assert_eq!(plan(22, None, Some(22), true), Some(Data::Keep), "the snapshot is gone but stable reads this data");
        assert_eq!(plan(22, None, Some(20), false), None);
    }

    #[test]
    fn finds_the_newest_pre_qa_snapshot() {
        let dir = TempDir::new("roalt-qa-test-").unwrap();
        assert_eq!(preqa(&dir.0), None);
        for n in ["roalt-preqa-v20-20261215-101010.db", "roalt-preqa-v21-20261216-000000.db", "roalt-preqa-v99-20261216-000000.db.key", "roalt-v26-20271216-000000.db", "roalt-preqa-vx-20271216-000000.db", "roalt-preqa-v30-2027.db"] {
            std::fs::write(dir.0.join(n), b"").unwrap();
        }
        assert_eq!(preqa(&dir.0), Some(("roalt-preqa-v21-20261216-000000.db".into(), 21)));
    }

    #[test]
    fn joining_again_keeps_only_the_newest_pre_qa_snapshot() {
        let dir = TempDir::new("roalt-qa-test-").unwrap();
        let path = dir.0.join("roalt.db");
        let db = Db::open(&path).unwrap();
        let snaps = snapshot_dir(&path);
        std::fs::create_dir_all(&snaps).unwrap();
        let old = snaps.join("roalt-preqa-v1-20000101-000000.db");
        std::fs::write(&old, b"old").unwrap();
        std::fs::write(key_path(&old), b"old key").unwrap();
        take_preqa(&db).unwrap();
        let (name, v) = preqa(&snaps).unwrap();
        assert_eq!(v, db.schema_version().unwrap());
        assert!(snaps.join(&name).exists() && key_path(&snaps.join(&name)).exists());
        assert!(!old.exists() && !key_path(&old).exists(), "the older one is gone");
        drop(db);
        assert!(Db::open(&snaps.join(&name)).is_ok(), "the snapshot opens with its own key");
    }

    fn setup(marker: &str, with_snapshot: bool) -> TempDir {
        let dir = TempDir::new("roalt-qa-test-").unwrap();
        for f in FILES {
            std::fs::write(dir.0.join(f), format!("qa {f}")).unwrap();
        }
        if with_snapshot {
            let snaps = dir.0.join("snapshots");
            std::fs::create_dir(&snaps).unwrap();
            std::fs::write(snaps.join("roalt-preqa-v20-20261215-101010.db"), b"stable data").unwrap();
            std::fs::write(snaps.join("roalt-preqa-v20-20261215-101010.db.key"), b"stable key").unwrap();
        }
        std::fs::write(dir.0.join(MARKER), marker).unwrap();
        dir
    }

    #[test]
    fn the_next_start_puts_the_pre_qa_data_back() {
        let dir = setup(r#""roalt-preqa-v20-20261215-101010.db""#, true);
        assert!(apply_pending(&dir.0, &FILES).unwrap(), "restored");
        assert_eq!(std::fs::read(dir.0.join("roalt.db")).unwrap(), b"stable data");
        assert_eq!(std::fs::read(dir.0.join("roalt.db.key")).unwrap(), b"stable key");
        assert!(!dir.0.join("roalt.db-wal").exists(), "the QA build's journal never lands on the old data");
        assert!(!dir.0.join(MARKER).exists());
        assert!(dir.0.join("snapshots/roalt-preqa-v20-20261215-101010.db").exists(), "copied, not moved");
    }

    #[test]
    fn starting_fresh_clears_the_database() {
        let dir = setup("null", false);
        assert!(!apply_pending(&dir.0, &FILES).unwrap());
        assert!(FILES.iter().all(|f| !dir.0.join(f).exists()));
        assert!(!dir.0.join(MARKER).exists());
    }

    #[test]
    fn nothing_is_deleted_when_the_snapshot_is_gone() {
        let dir = setup(r#""roalt-preqa-v20-20261215-101010.db""#, false);
        assert!(!apply_pending(&dir.0, &FILES).unwrap());
        assert_eq!(std::fs::read(dir.0.join("roalt.db")).unwrap(), b"qa roalt.db");
        assert!(!dir.0.join(MARKER).exists(), "a note that can't be followed isn't followed every start");

        let odd = setup(r#""..\\roalt.db""#, true);
        assert!(!apply_pending(&odd.0, &FILES).unwrap());
        assert_eq!(std::fs::read(odd.0.join("roalt.db")).unwrap(), b"qa roalt.db");
        assert!(!odd.0.join(MARKER).exists(), "a marker RoALT didn't write is dropped");
    }

    #[test]
    fn a_qa_build_drops_the_note_of_an_install_that_never_ran() {
        let dir = setup(r#""roalt-preqa-v20-20261215-101010.db""#, true);
        drop_pending(&dir.0);
        assert!(!dir.0.join(MARKER).exists());
        assert_eq!(std::fs::read(dir.0.join("roalt.db")).unwrap(), b"qa roalt.db");
    }
}
