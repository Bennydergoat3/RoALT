use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{Kdf, master};
use crate::error::{AppError, Result};

pub const MAGIC: &[u8; 8] = b"ROALTBK1";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at: i64,
    pub accounts: Vec<BackupAccount>,
    pub groups: Vec<BackupGroup>,
    #[serde(default)]
    pub favourites: Vec<BackupFavourite>,
    #[serde(default)]
    pub settings: Option<serde_json::Value>,
    #[serde(default)]
    pub discord_webhook: Option<Zeroizing<String>>,
    #[serde(default)]
    pub game_rules: Vec<crate::model::GameRule>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFavourite {
    pub name: String,
    pub target: crate::model::LaunchTarget,
    pub user_ids: Vec<i64>,
    pub in_tray: bool,
    #[serde(default)]
    pub options: crate::model::FavouriteOptions,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupAccount {
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub notes: String,
    pub favourite: bool,
    pub sort_order: i64,
    pub groups: Vec<String>,
    pub cookie: Zeroizing<String>,
    #[serde(default)]
    pub allow_disconnect: Option<bool>,
    #[serde(default)]
    pub rejoin_same_server: Option<bool>,
    #[serde(default)]
    pub launch_args: Option<String>,
    #[serde(default)]
    pub discord_muted: bool,
    #[serde(default)]
    pub fps_cap: Option<u32>,
    #[serde(default)]
    pub full_quality: bool,
    #[serde(default)]
    pub main: bool,
    #[serde(default)]
    pub custom_flags: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    pub profile: Option<crate::performance::Profile>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupGroup {
    pub name: String,
    pub color: Option<String>,
    pub sort_order: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defaults: Option<crate::model::GroupDefaults>,
}

pub const CONFIG_FORMAT: &str = "roalt-config";
pub const MAX_CONFIG_BYTES: u64 = 1 << 20;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    pub format: String,
    pub version: u32,
    pub exported_at: i64,
    pub groups: Vec<BackupGroup>,
    pub favourites: Vec<BackupFavourite>,
    pub settings: serde_json::Value,
}

pub fn parse_config(bytes: &[u8]) -> Result<ConfigFile> {
    serde_json::from_slice::<ConfigFile>(bytes)
        .ok()
        .filter(|c| c.format == CONFIG_FORMAT && c.version == 1)
        .ok_or_else(|| AppError::Invalid(tr!("This isn't a RoALT settings file.")))
}

const HEADER_LEN: usize = MAGIC.len() + 3 * 4 + 16;
const SEAL_OVERHEAD: usize = 12 + 16;
const MAX_M_KIB: u32 = 1024 * 1024;
const MAX_T: u32 = 20;
const MAX_P: u32 = 16;

pub fn write(path: &Path, password: &str, payload: &BackupPayload) -> Result<()> {
    let kdf = master::new_recovery_kdf();
    let mut out = MAGIC.to_vec();
    for v in [kdf.m_kib, kdf.t, kdf.p] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&kdf.salt);
    let json = Zeroizing::new(
        serde_json::to_vec(payload).map_err(|e| {
            log::warn!("could not encode the backup ({:?})", e.classify());
            AppError::Internal(tr!("Could not encode the backup."))
        })?,
    );
    let key = master::derive_key(password, &kdf)?;
    let sealed = master::seal(&key, &out, &json)?;
    out.extend_from_slice(&sealed);
    write_atomic(path, &out)
}

pub fn read(path: &Path, password: &str) -> Result<BackupPayload> {
    let not_backup = || AppError::Invalid(tr!("This isn't a RoALT backup."));
    if fs::metadata(path)?.len() > 64 << 20 {
        return Err(not_backup());
    }
    let bytes = fs::read(path)?;
    if bytes.len() < HEADER_LEN + SEAL_OVERHEAD || !bytes.starts_with(MAGIC) {
        log::debug!("not a backup: bad magic or truncated ({} bytes)", bytes.len());
        return Err(not_backup());
    }
    let (header, sealed) = bytes.split_at(HEADER_LEN);
    let word = |i: usize| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
    let kdf = Kdf { m_kib: word(8), t: word(12), p: word(16), salt: header[20..].to_vec() };
    if kdf.m_kib > MAX_M_KIB || kdf.t > MAX_T || kdf.p > MAX_P {
        log::debug!("not a backup: absurd KDF cost (m {} KiB, t {}, p {})", kdf.m_kib, kdf.t, kdf.p);
        return Err(not_backup());
    }
    let key = master::derive_key(password, &kdf).map_err(|e| {
        log::debug!("not a backup: key derivation failed: {e}");
        not_backup()
    })?;
    let json = master::open(&key, header, sealed).map_err(|_| AppError::WrongPassword)?;
    // The serde error could quote a cookie: only where it broke is logged.
    serde_json::from_slice(&json).map_err(|e| {
        log::warn!("backup payload unreadable ({:?} at {}:{})", e.classify(), e.line(), e.column());
        not_backup()
    })
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let res = fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(res?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "backup pass";

    fn tmp_path() -> PathBuf {
        std::env::temp_dir().join(format!("roalt-test-{}.roalt", uuid::Uuid::new_v4()))
    }

    fn sample() -> BackupPayload {
        BackupPayload {
            favourites: vec![BackupFavourite {
                name: "Sky".into(),
                target: crate::model::LaunchTarget::Place { place_id: 1, launch_data: None },
                user_ids: vec![42],
                in_tray: true,
                options: crate::model::FavouriteOptions { profile: Some(crate::performance::Profile { fps_cap: Some(30), ..Default::default() }), ..Default::default() },
                groups: Vec::new(),
            }],
            game_rules: Vec::new(),
            settings: Some(serde_json::json!({ "fpsCap": 30 })),
            discord_webhook: Some(Zeroizing::new("https://discord.com/api/webhooks/1/x".into())),
            version: 1,
            exported_at: 1_700_000_000,
            accounts: vec![BackupAccount {
                user_id: 42,
                username: "builder".into(),
                display_name: "Builder".into(),
                alias: "main".into(),
                notes: String::new(),
                favourite: true,
                sort_order: 0,
                groups: vec!["Mains".into()],
                cookie: Zeroizing::new("fake-cookie".into()),
                allow_disconnect: Some(true),
                rejoin_same_server: Some(true),
                launch_args: Some("--x".into()),
                discord_muted: true,
                fps_cap: Some(30),
                full_quality: true,
                main: true,
                custom_flags: Some([("FFlagDebugSkyGray".into(), "True".into())].into()),
                profile: Some(crate::performance::Profile { fps_cap: Some(10), ..Default::default() }),
            }],
            groups: vec![BackupGroup { name: "Mains".into(), color: None, sort_order: 0, defaults: None }],
        }
    }

    #[test]
    fn older_backups_have_no_custom_flags() {
        let mut v = serde_json::to_value(&sample().accounts[0]).unwrap();
        v.as_object_mut().unwrap().remove("customFlags");
        v.as_object_mut().unwrap().remove("profile");
        let a: BackupAccount = serde_json::from_value(v).unwrap();
        assert!(a.custom_flags.is_none(), "None keeps the account's own flags on import");
        assert!(a.profile.is_none(), "and its own profile");
    }

    #[test]
    fn round_trip_and_wrong_password() {
        let path = tmp_path();
        write(&path, PASSWORD, &sample()).unwrap();
        let tmp_left = PathBuf::from(format!("{}.tmp", path.display())).exists();
        let back = read(&path, PASSWORD);
        let wrong = read(&path, "other pass");
        let _ = fs::remove_file(&path);

        assert!(!tmp_left);
        let back = back.unwrap();
        assert_eq!((back.version, back.exported_at), (1, 1_700_000_000));
        assert_eq!(back.accounts[0].cookie.as_str(), "fake-cookie");
        assert_eq!(back.accounts[0].groups, ["Mains"]);
        assert_eq!(back.accounts[0].custom_flags.as_ref().unwrap()["FFlagDebugSkyGray"], "True");
        assert_eq!(back.groups[0].name, "Mains");
        assert_eq!(back.favourites[0].options.profile.as_ref().unwrap().fps_cap, Some(30));
        assert_eq!(back.settings.unwrap()["fpsCap"], 30);
        assert_eq!(back.discord_webhook.unwrap().as_str(), "https://discord.com/api/webhooks/1/x");
        assert!(matches!(wrong, Err(AppError::WrongPassword)));
    }

    #[test]
    fn a_backup_with_the_removed_macros_still_reads() {
        let old: BackupPayload = serde_json::from_str(r#"{"version":1,"exportedAt":5,"accounts":[],"groups":[],"favourites":[],"macros":[{"name":"x","body":"Send 'w'"}]}"#).unwrap();
        assert_eq!(old.exported_at, 5);
        assert!(old.settings.is_none() && old.discord_webhook.is_none(), "a backup from before settings were in it");
    }

    #[test]
    fn rejects_files_that_are_not_backups() {
        let path = tmp_path();
        write(&path, PASSWORD, &sample()).unwrap();
        let good = fs::read(&path).unwrap();
        let check = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            read(&path, PASSWORD)
        };
        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        let mut absurd_cost = good.clone();
        absurd_cost[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let rejected = [check(&bad_magic), check(&good[..30]), check(&absurd_cost), check(b"")];
        let cut_body = check(&good[..good.len() - 1]);
        let _ = fs::remove_file(&path);

        for r in rejected {
            assert!(matches!(r, Err(AppError::Invalid(m)) if m == "This isn't a RoALT backup."));
        }
        assert!(matches!(cut_body, Err(AppError::WrongPassword)));
    }

    fn config() -> ConfigFile {
        let mut b = sample();
        b.favourites.push(BackupFavourite {
            name: "Follow".into(),
            target: crate::model::LaunchTarget::FollowUser { user_id: 7 },
            user_ids: Vec::new(),
            in_tray: false,
            options: Default::default(),
            groups: vec!["Mains".into()],
        });
        ConfigFile { format: CONFIG_FORMAT.into(), version: 1, exported_at: 5, groups: b.groups, favourites: b.favourites, settings: serde_json::json!({ "fpsCap": 20, "language": "de" }) }
    }

    #[test]
    fn config_round_trips_and_wrong_formats_are_refused() {
        let back = parse_config(&serde_json::to_vec(&config()).unwrap()).unwrap();
        assert_eq!((back.favourites.len(), back.groups[0].name.as_str(), back.settings["fpsCap"].as_u64()), (2, "Mains", Some(20)));
        assert_eq!(back.favourites[0].options.profile.as_ref().unwrap().fps_cap, Some(30));
        let other = |format: &str, version: u32| serde_json::to_vec(&ConfigFile { format: format.into(), version, ..config() }).unwrap();
        for bytes in [other("roalt-backup", 1), other(CONFIG_FORMAT, 2), b"{}".to_vec(), b"not json".to_vec()] {
            assert!(matches!(parse_config(&bytes), Err(AppError::Invalid(m)) if m == "This isn't a RoALT settings file."));
        }
    }

    #[test]
    fn a_config_file_carries_no_secrets() {
        let text = String::from_utf8(serde_json::to_vec(&config()).unwrap()).unwrap().to_lowercase();
        for secret in ["cookie", "webhook", "linkcode", "accesscode"] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
}
