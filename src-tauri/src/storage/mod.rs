mod cipher;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Row, params};
use rusqlite_migration::{M, Migrations};

use crate::commands::now_ms;
use crate::error::{AppError, Result};
use crate::model::{AccountPatch, AccountStatus, AccountSummary, ActivityEvent, ActivityKind, Crash, CrashKind, Group, GroupDefaults, GroupInput, PlayedServer, PlaytimeDay, PlaytimeRow, RemoteRole, SecurityEvent, SecurityEventKind, ServerVisit, Settings, Standing, VaultMode};
use crate::vault::{Kdf, RecoveryRecord, VaultRecord};

pub struct NewAccount<'a> {
    pub user_id: i64,
    pub username: &'a str,
    pub display_name: &'a str,
    pub cookie: &'a [u8],
    pub status: AccountStatus,
    pub checked_at: Option<i64>,
}

pub struct AccountMeta {
    pub alias: String,
    pub notes: String,
    pub favourite: bool,
}

pub struct Db {
    conn: Mutex<Connection>,
    readers: Vec<Mutex<Connection>>,
    next_reader: AtomicUsize,
    settings_cache: RwLock<Option<Arc<Settings>>>,
    rules_cache: RwLock<Option<Arc<HashMap<i64, crate::model::GameRule>>>>,
    last_tracked: Mutex<Option<Vec<(String, String)>>>,
    settings_change: Mutex<()>,
    file: Option<PathBuf>,
    found_version: i64,
}

pub fn key_path(db: &Path) -> PathBuf {
    cipher::beside(db, ".key")
}

#[derive(Debug, PartialEq)]
pub struct FirstSession {
    pub replaced: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RemoteDeviceRow {
    pub id: String,
    pub label: String,
    pub pubkey: Vec<u8>,
    pub room_token: String,
    pub role: RemoteRole,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
}

pub struct FavouriteRow {
    pub id: i64,
    pub name: String,
    pub target: Vec<u8>,
    pub account_ids: Vec<i64>,
    pub in_tray: bool,
    pub sort_order: i64,
    pub options: crate::model::FavouriteOptions,
}

const PUBLIC_GUARD_OFF_ONCE: &str = "public_guard_default_v2";
const BACKGROUND_COVER_ONCE: &str = "background_cover_v2";
const TUNER_FROM_MAIN_FIRST_ONCE: &str = "tuner_from_main_first";
const ADVANCED_FOR_EXISTING_ONCE: &str = "advanced_for_existing";
const MAX_ALIAS: usize = 64;
const MAX_NOTES: usize = 2000;
const MAX_GROUP_NAME: usize = 40;
const MAX_CRASHES: i64 = 200;
const MAX_SERVERS: i64 = 50;
const PLAYTIME_DAYS: i64 = 90;
const ACTIVITY_MS: i64 = 14 * 24 * 3_600_000;
const MAX_ACTIVITY_ROWS: i64 = 5000;
const MAX_SECURITY_EVENTS: i64 = 500;
const MAX_TUNER_EVENTS: i64 = 1000;

pub struct NewCrash<'a> {
    pub instance_id: &'a str,
    pub account_id: i64,
    pub kind: CrashKind,
    pub at: i64,
    pub uptime_ms: i64,
    pub reason: Option<&'a str>,
    pub place_id: Option<i64>,
    pub log_path: Option<&'a str>,
}

pub struct NewEvent<'a> {
    pub at: i64,
    pub account_id: Option<i64>,
    pub instance_id: Option<&'a str>,
    pub kind: ActivityKind,
    pub detail: Option<&'a str>,
}

const ACCOUNT_SELECT: &str = "SELECT a.id, a.user_id, a.username, a.display_name, a.alias, a.notes, \
     a.favourite, a.sort_order, \
     (SELECT group_concat(ag.group_id ORDER BY g.sort_order, g.id) \
        FROM account_groups ag JOIN groups g ON g.id = ag.group_id WHERE ag.account_id = a.id), \
     a.status, a.status_checked_at, a.created_at, a.allow_disconnect, a.launch_args, a.discord_muted, a.fps_cap, a.full_quality, a.is_main, \
     a.custom_flags, a.client_limits, a.profile, a.refreshed_at, a.standing, a.standing_until, a.rejoin_same_server \
     FROM accounts a";

const GROUP_SELECT: &str = "SELECT id, name, color, sort_order, defaults FROM groups";

pub type AccountCacheRow = (i64, i64, Option<(String, i64)>);

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        cipher::resume(path)?;
        let key = if key_path(path).exists() {
            cipher::read_key(path)?
        } else if path.exists() {
            cipher::migrate(path)?
        } else {
            cipher::new_key(&key_path(path))?
        };
        let conn = Connection::open(path)?;
        cipher::unlock(&conn, &key)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; \
             PRAGMA synchronous = NORMAL; \
             PRAGMA temp_store = MEMORY; \
             PRAGMA cache_size = -16000; \
             PRAGMA secure_delete = OFF; \
             PRAGMA mmap_size = 0;",
        )?;
        let db = Db::init_with_key(conn, Some(path.to_owned()), Some(&key));
        drop(key);
        db
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.reader().query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    pub fn found_version(&self) -> i64 {
        self.found_version
    }

    pub fn snapshot_as(&self, name: &str) -> Result<PathBuf> {
        let file = self.file.as_ref().ok_or_else(|| AppError::Internal("an in-memory database has no snapshots".into()))?;
        let dir = snapshot_dir(file);
        std::fs::create_dir_all(&dir)?;
        let to = dir.join(name);
        export_to(&self.writer(), file, &to)?;
        Ok(to)
    }

    pub fn open_in_memory() -> Result<Db> {
        Db::init(Connection::open_in_memory()?, None)
    }

    fn init(conn: Connection, file: Option<PathBuf>) -> Result<Db> {
        Db::init_with_key(conn, file, None)
    }

    fn init_with_key(mut conn: Connection, file: Option<PathBuf>, key: Option<&[u8]>) -> Result<Db> {
        conn.busy_timeout(Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA secure_delete = OFF; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -16000; PRAGMA mmap_size = 0;")?;
        let found_version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if let Some(file) = &file
            && (1..STEPS.len() as i64).contains(&found_version)
            && let Err(e) = snapshot(&conn, file, found_version)
        {
            log::error!("no snapshot before migrating the database from version {found_version}: {e}");
        }
        migrations().to_latest(&mut conn).map_err(|e| {
            log::error!("database migration failed: {e}");
            match e {
                rusqlite_migration::Error::MigrationDefinition(rusqlite_migration::MigrationDefinitionError::DatabaseTooFarAhead) => {
                    AppError::Invalid(tr!("This data was saved by a newer RoALT. Install the newest RoALT to open it. Nothing was changed."))
                }
                e => AppError::Storage(e.to_string()),
            }
        })?;
        let mut readers = Vec::new();
        if let (Some(path), Some(k)) = (&file, key) {
            for _ in 0..3 {
                if let Ok(rc) = Connection::open(path)
                    && cipher::unlock(&rc, k).is_ok()
                {
                    let _ = rc.busy_timeout(Duration::from_secs(5));
                    let _ = rc.execute_batch("PRAGMA query_only = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -8000; PRAGMA mmap_size = 0;");
                    readers.push(Mutex::new(rc));
                }
            }
        }
        let db = Db {
            conn: Mutex::new(conn),
            readers,
            next_reader: AtomicUsize::new(0),
            settings_cache: RwLock::new(None),
            rules_cache: RwLock::new(None),
            last_tracked: Mutex::new(None),
            settings_change: Mutex::new(()),
            file,
            found_version,
        };
        db.run_startup_once_migrations()?;
        Ok(db)
    }

    fn run_startup_once_migrations(&self) -> Result<()> {
        let mut present: HashMap<String, String> = HashMap::new();
        {
            let c = self.reader();
            let mut st = c.prepare("SELECT key, value FROM settings WHERE key IN (?1, ?2, ?3, ?4, 'settings')")?;
            let rows = st.query_map(
                params![PUBLIC_GUARD_OFF_ONCE, BACKGROUND_COVER_ONCE, TUNER_FROM_MAIN_FIRST_ONCE, ADVANCED_FOR_EXISTING_ONCE],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )?;
            for row in rows {
                let (k, v) = row?;
                present.insert(k, v);
            }
        }
        if present.contains_key(PUBLIC_GUARD_OFF_ONCE)
            && present.contains_key(BACKGROUND_COVER_ONCE)
            && present.contains_key(TUNER_FROM_MAIN_FIRST_ONCE)
            && present.contains_key(ADVANCED_FOR_EXISTING_ONCE)
        {
            if let Some(j) = present.get("settings") {
                let parsed = serde_json::from_str::<Settings>(j).ok().or_else(|| readable_settings(j)).unwrap_or_default();
                *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(parsed));
            }
            return Ok(());
        }
        self.public_guard_off_once()?;
        self.background_cover_once()?;
        self.tuner_from_main_first_once()?;
        self.advanced_for_existing_once()?;
        Ok(())
    }

    fn public_guard_off_once(&self) -> Result<()> {
        if self.setting_value(PUBLIC_GUARD_OFF_ONCE)?.is_some() {
            return Ok(());
        }
        if let Some(mut s) = self.setting_value("settings")?.and_then(|j| serde_json::from_str::<Settings>(&j).ok())
            && !s.allow_public_networks
        {
            s.allow_public_networks = true;
            self.save_settings(&s)?;
        }
        self.set_setting_value(PUBLIC_GUARD_OFF_ONCE, Some("1"))
    }

    fn background_cover_once(&self) -> Result<()> {
        if self.setting_value(BACKGROUND_COVER_ONCE)?.is_some() {
            return Ok(());
        }
        let cover = Settings::default().background_dim;
        if let Some(mut s) = self.setting_value("settings")?.and_then(|j| serde_json::from_str::<Settings>(&j).ok())
            && s.background_dim > cover
        {
            s.background_dim = cover;
            self.save_settings(&s)?;
        }
        self.set_setting_value(BACKGROUND_COVER_ONCE, Some("1"))
    }

    fn tuner_from_main_first_once(&self) -> Result<()> {
        if self.setting_value(TUNER_FROM_MAIN_FIRST_ONCE)?.is_some() {
            return Ok(());
        }
        let raw = self.setting_value("settings")?.and_then(|j| serde_json::from_str::<serde_json::Value>(&j).ok());
        if raw.as_ref().and_then(|j| j.get("mainFirst")).and_then(serde_json::Value::as_bool) == Some(true) {
            let mut s = self.settings()?;
            s.tuner.mode = crate::model::TunerMode::Auto;
            self.save_settings(&s)?;
        }
        self.set_setting_value(TUNER_FROM_MAIN_FIRST_ONCE, Some("1"))
    }

    fn advanced_for_existing_once(&self) -> Result<()> {
        if self.setting_value(ADVANCED_FOR_EXISTING_ONCE)?.is_some() {
            return Ok(());
        }
        if !self.accounts()?.is_empty() {
            self.save_settings(&Settings { advanced_mode: true, ..self.settings()? })?;
        }
        self.set_setting_value(ADVANCED_FOR_EXISTING_ONCE, Some("1"))
    }

    pub fn copy_to<T>(&self, path: &Path, then: impl FnOnce() -> Result<T>) -> Result<T> {
        if path.exists() {
            return Err(AppError::Invalid(tr!("That folder already has a RoALT database.")));
        }
        let conn = self.conn();
        match &self.file {
            Some(file) => export_to(&conn, file, path)?,
            None => {
                let path = path.to_str().ok_or_else(|| AppError::Invalid(tr!("That folder's name can't be used.")))?;
                conn.execute("VACUUM INTO ?1", [path])?;
            }
        }
        let out = then();
        drop(conn);
        out
    }

    fn writer(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| {
            log::warn!("database lock was poisoned by an earlier panic; recovering");
            self.conn.clear_poison();
            e.into_inner()
        })
    }

    fn reader(&self) -> MutexGuard<'_, Connection> {
        if self.readers.is_empty() {
            return self.writer();
        }
        let i = self.next_reader.fetch_add(1, Ordering::Relaxed) % self.readers.len();
        self.readers[i].lock().unwrap_or_else(|e| {
            self.readers[i].clear_poison();
            e.into_inner()
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        #[cfg(test)]
        {
            *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
            *self.rules_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
        }
        self.writer()
    }

    pub fn vault_record(&self) -> Result<Option<VaultRecord>> {
        let sql = "SELECT mode, wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p FROM vault WHERE id = 1";
        let rec = self
            .conn()
            .query_row(sql, [], |r| {
                let mode = match r.get::<_, String>(0)?.as_str() {
                    "master" => VaultMode::Master,
                    "dpapi" => VaultMode::Dpapi,
                    other => {
                        log::warn!("unknown vault mode {other:?}; treating it as dpapi");
                        VaultMode::Dpapi
                    }
                };
                let kdf = match (r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?) {
                    (Some(salt), Some(m_kib), Some(t), Some(p)) => Some(Kdf { salt, m_kib, t, p }),
                    _ => None,
                };
                Ok(VaultRecord { mode, wrapped_key: r.get(1)?, kdf })
            })
            .optional()?;
        Ok(rec)
    }

    pub fn save_vault_record(&self, rec: &VaultRecord) -> Result<()> {
        self.save_vault(rec, None)
    }

    pub fn save_vault_and_recovery(&self, rec: &VaultRecord, recovery: &RecoveryRecord) -> Result<()> {
        self.save_vault(rec, Some(recovery))
    }

    fn save_vault(&self, rec: &VaultRecord, recovery: Option<&RecoveryRecord>) -> Result<()> {
        let (mode, kdf) = match rec.mode {
            VaultMode::Dpapi => ("dpapi", None),
            VaultMode::Master => ("master", rec.kdf.as_ref()),
        };
        let mut c = self.conn();
        let _ = c.execute_batch("PRAGMA secure_delete = ON;");
        let res = (|| -> Result<()> {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO vault (id, mode, wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p) \
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
                params![mode, rec.wrapped_key, kdf.map(|k| &k.salt), kdf.map(|k| k.m_kib), kdf.map(|k| k.t), kdf.map(|k| k.p)],
            )?;
            if rec.mode == VaultMode::Dpapi {
                tx.execute("DELETE FROM vault_recovery", [])?;
            }
            if let Some(r) = recovery {
                write_recovery(&tx, r)?;
            }
            tx.commit()?;
            flush_old_wraps(&c)
        })();
        let _ = c.execute_batch("PRAGMA secure_delete = OFF;");
        res
    }

    pub fn recovery_record(&self) -> Result<Option<RecoveryRecord>> {
        let sql = "SELECT wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p FROM vault_recovery WHERE id = 1";
        let rec = self
            .reader()
            .query_row(sql, [], |r| {
                Ok(RecoveryRecord { wrapped_key: r.get(0)?, kdf: Kdf { salt: r.get(1)?, m_kib: r.get(2)?, t: r.get(3)?, p: r.get(4)? } })
            })
            .optional()?;
        Ok(rec)
    }

    pub fn save_recovery_record(&self, recovery: &RecoveryRecord) -> Result<()> {
        let c = self.conn();
        let _ = c.execute_batch("PRAGMA secure_delete = ON;");
        let res = write_recovery(&c, recovery).and_then(|()| flush_old_wraps(&c));
        let _ = c.execute_batch("PRAGMA secure_delete = OFF;");
        res
    }

    pub fn accounts(&self) -> Result<Vec<AccountSummary>> {
        let c = self.reader();
        let mut st = c.prepare(&format!("{ACCOUNT_SELECT} ORDER BY a.is_main DESC, a.sort_order, a.id"))?;
        Ok(st.query_map([], account_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn account_count(&self) -> Result<u32> {
        Ok(self.reader().query_row("SELECT count(*) FROM accounts", [], |r| r.get(0))?)
    }

    pub fn account_ids(&self) -> Result<Vec<i64>> {
        let c = self.reader();
        let mut st = c.prepare("SELECT id FROM accounts ORDER BY is_main DESC, sort_order, id")?;
        Ok(st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn main_account(&self) -> Result<Option<i64>> {
        Ok(self.reader().query_row("SELECT id FROM accounts WHERE is_main = 1", [], |r| r.get(0)).optional()?)
    }

    pub fn account(&self, id: i64) -> Result<AccountSummary> {
        Ok(self.reader().query_row(&format!("{ACCOUNT_SELECT} WHERE a.id = ?1"), [id], account_row)?)
    }

    pub fn full_quality_accounts(&self) -> Result<Vec<i64>> {
        let groups = self.groups()?;
        let c = self.conn();
        let mut st = c.prepare("SELECT id FROM accounts WHERE full_quality = 1")?;
        let mut ids: Vec<i64> = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if groups.iter().any(|g| g.defaults.full_quality.is_some()) {
            let mut st = c.prepare("SELECT account_id, group_id FROM account_groups")?;
            let pairs: Vec<(i64, i64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            let mut members: Vec<i64> = pairs.iter().map(|p| p.0).collect();
            members.sort_unstable();
            members.dedup();
            for account in members {
                if ids.contains(&account) {
                    continue;
                }
                let says = groups.iter().filter(|g| pairs.contains(&(account, g.id))).find_map(|g| g.defaults.full_quality);
                if says == Some(true) {
                    ids.push(account);
                }
            }
        }
        Ok(ids)
    }

    pub fn account_id_for_user(&self, user_id: i64) -> Result<Option<i64>> {
        let sql = "SELECT id FROM accounts WHERE user_id = ?1";
        Ok(self.conn().query_row(sql, [user_id], |r| r.get(0)).optional()?)
    }

    pub fn upsert_account(&self, a: &NewAccount) -> Result<i64> {
        let sql = "INSERT INTO accounts \
             (id, user_id, username, display_name, cookie, status, status_checked_at, sort_order, created_at, updated_at) \
             VALUES (MAX((SELECT COALESCE(MAX(id), 0) FROM accounts), \
                         (SELECT COALESCE(CAST(MAX(value) AS INTEGER), 0) FROM settings WHERE key = 'last_account_id')) + 1, \
                     ?1, ?2, ?3, ?4, ?5, ?6, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM accounts), ?7, ?7) \
             ON CONFLICT (user_id) DO UPDATE SET username = excluded.username, \
             display_name = excluded.display_name, cookie = excluded.cookie, status = excluded.status, \
             status_checked_at = excluded.status_checked_at, updated_at = excluded.updated_at \
             RETURNING id";
        let p = params![a.user_id, a.username, a.display_name, a.cookie, a.status.as_str(), a.checked_at, now_ms()];
        Ok(self.conn().query_row(sql, p, |r| r.get(0))?)
    }

    pub fn set_client_limits(&self, id: i64, prefs: Option<&crate::model::ClientPrefs>) -> Result<()> {
        let json = prefs.map(serde_json::to_string).transpose().map_err(|e| AppError::Internal(e.to_string()))?;
        found(self.conn().execute("UPDATE accounts SET client_limits = ?2 WHERE id = ?1", params![id, json])?)
    }

    pub fn remember_client_prefs(&self, id: i64, prefs: crate::model::ClientPrefs) -> Result<()> {
        let own = AccountSummary { client_limits: None, ..self.account(id)? };
        let inherited = with_group_defaults(own, &self.groups()?).client_limits.unwrap_or_default();
        self.set_client_limits(id, (inherited != prefs).then_some(&prefs))
    }

    pub fn account_profiles(&self) -> Result<std::collections::HashMap<i64, crate::performance::Profile>> {
        let c = self.reader();
        let mut st = c.prepare("SELECT id, profile FROM accounts WHERE profile IS NOT NULL")?;
        let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(rows.into_iter().filter_map(|(id, j)| Some((id, serde_json::from_str(&j).ok()?))).collect())
    }

    pub fn game_rules(&self) -> Result<std::collections::HashMap<i64, crate::model::GameRule>> {
        if let Some(cached) = self.rules_cache.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok((**cached).clone());
        }
        let c = self.writer();
        if let Some(cached) = self.rules_cache.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok((**cached).clone());
        }
        let mut st = c.prepare("SELECT universe_id, name, profile FROM game_rules")?;
        let rows: Vec<(i64, String, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let map: HashMap<i64, crate::model::GameRule> = rows
            .into_iter()
            .filter_map(|(universe_id, name, j)| Some((universe_id, crate::model::GameRule { universe_id, name, profile: serde_json::from_str(&j).ok()? })))
            .collect();
        *self.rules_cache.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(map.clone()));
        Ok(map)
    }

    pub fn game_rule_for(&self, i: &crate::model::Instance) -> Option<crate::performance::Profile> {
        self.game_rules().ok()?.remove(&i.universe_id?).map(|r| r.profile)
    }

    pub fn set_game_rule(&self, universe_id: i64, name: &str, profile: &crate::performance::Profile) -> Result<()> {
        let json = serde_json::to_string(profile).map_err(|e| AppError::Internal(e.to_string()))?;
        let sql = "INSERT OR REPLACE INTO game_rules (universe_id, name, profile, created_at) VALUES (?1, ?2, ?3, ?4)";
        let c = self.writer();
        c.execute(sql, params![universe_id, name, json, now_ms()])?;
        *self.rules_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }

    pub fn remove_game_rule(&self, universe_id: i64) -> Result<()> {
        let c = self.writer();
        c.execute("DELETE FROM game_rules WHERE universe_id = ?1", [universe_id])?;
        *self.rules_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }

    pub fn set_meta(&self, id: i64, meta: &AccountMeta) -> Result<()> {
        write_meta(&self.conn(), id, meta)
    }

    pub fn update_account(&self, id: i64, patch: &AccountPatch) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let sql = "SELECT alias, notes, favourite FROM accounts WHERE id = ?1";
        let mut m = tx.query_row(sql, [id], |r| {
            Ok(AccountMeta { alias: r.get(0)?, notes: r.get(1)?, favourite: r.get(2)? })
        })?;
        if let Some(v) = &patch.alias {
            m.alias = v.clone();
        }
        if let Some(v) = &patch.notes {
            m.notes = v.clone();
        }
        if let Some(v) = patch.favourite {
            m.favourite = v;
        }
        write_meta(&tx, id, &m)?;
        if let Some(ids) = &patch.group_ids {
            replace_groups(&tx, id, ids)?;
        }
        if let Some(v) = patch.allow_disconnect {
            tx.execute("UPDATE accounts SET allow_disconnect = ?2 WHERE id = ?1", params![id, v])?;
        }
        if let Some(v) = patch.rejoin_same_server {
            tx.execute("UPDATE accounts SET rejoin_same_server = ?2 WHERE id = ?1", params![id, v])?;
        }
        if let Some(v) = &patch.launch_args {
            let v = Some(v.trim()).filter(|v| !v.is_empty());
            tx.execute("UPDATE accounts SET launch_args = ?2 WHERE id = ?1", params![id, v])?;
        }
        if let Some(v) = patch.discord_muted {
            tx.execute("UPDATE accounts SET discord_muted = ?2 WHERE id = ?1", params![id, v])?;
        }
        if let Some(v) = patch.fps_cap {
            tx.execute("UPDATE accounts SET fps_cap = ?2 WHERE id = ?1", params![id, Some(v).filter(|&v| v != 0)])?;
        }
        if let Some(v) = patch.full_quality {
            tx.execute("UPDATE accounts SET full_quality = ?2 WHERE id = ?1", params![id, v])?;
        }
        if patch.clear_client_limits == Some(true) {
            tx.execute("UPDATE accounts SET client_limits = NULL WHERE id = ?1", [id])?;
        }
        if let Some(v) = &patch.custom_flags {
            let json = if v.is_empty() { None } else { Some(serde_json::to_string(v).map_err(|e| AppError::Internal(e.to_string()))?) };
            tx.execute("UPDATE accounts SET custom_flags = ?2 WHERE id = ?1", params![id, json])?;
        }
        if let Some(v) = &patch.profile {
            let json = if *v == Default::default() { None } else { Some(serde_json::to_string(v).map_err(|e| AppError::Internal(e.to_string()))?) };
            tx.execute("UPDATE accounts SET profile = ?2 WHERE id = ?1", params![id, json])?;
        }
        if let Some(v) = patch.main {
            if v {
                tx.execute("UPDATE accounts SET is_main = 0 WHERE id <> ?1 AND is_main = 1", [id])?;
            }
            tx.execute("UPDATE accounts SET is_main = ?2 WHERE id = ?1", params![id, v])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn account_cookie(&self, id: i64) -> Result<(i64, Vec<u8>)> {
        let sql = "SELECT user_id, cookie FROM accounts WHERE id = ?1";
        Ok(self.reader().query_row(sql, [id], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    pub fn all_account_cookies(&self) -> Result<Vec<(i64, i64, Vec<u8>)>> {
        let c = self.reader();
        let mut st = c.prepare("SELECT id, user_id, cookie FROM accounts")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn commit_key_rotation(
        &self,
        rec: &VaultRecord,
        cookies: &[(i64, Vec<u8>)],
        favourites: &[(i64, Vec<u8>)],
        values: &[(&str, Option<String>)],
    ) -> Result<()> {
        let (mode, kdf) = match rec.mode {
            VaultMode::Dpapi => ("dpapi", None),
            VaultMode::Master => ("master", rec.kdf.as_ref()),
        };
        let now = now_ms();
        let mut c = self.conn();
        let _ = c.execute_batch("PRAGMA secure_delete = ON;");
        let res = (|| -> Result<()> {
            let tx = c.transaction()?;
            tx.execute(
                "INSERT OR REPLACE INTO vault (id, mode, wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p) \
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)",
                params![mode, rec.wrapped_key, kdf.map(|k| &k.salt), kdf.map(|k| k.m_kib), kdf.map(|k| k.t), kdf.map(|k| k.p)],
            )?;
            tx.execute("DELETE FROM vault_recovery", [])?;
            for (id, blob) in cookies {
                tx.execute("UPDATE accounts SET cookie = ?2, updated_at = ?3 WHERE id = ?1", params![id, blob, now])?;
            }
            for (id, blob) in favourites {
                tx.execute("UPDATE favourites SET target = ?2 WHERE id = ?1", params![id, blob])?;
            }
            for (key, value) in values {
                if let Some(value) = value {
                    tx.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![key, value])?;
                }
            }
            tx.commit()?;
            if values.iter().any(|(k, v)| *k == "settings" && v.is_some()) {
                *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
            }
            flush_old_wraps(&c)
        })();
        let _ = c.execute_batch("PRAGMA secure_delete = OFF;");
        res
    }

    pub fn set_cookie(&self, id: i64, blob: &[u8]) -> Result<()> {
        let sql = "UPDATE accounts SET cookie = ?2, updated_at = ?3 WHERE id = ?1";
        found(self.conn().execute(sql, params![id, blob, now_ms()])?)
    }

    pub fn set_refreshed(&self, id: i64, at: i64) -> Result<()> {
        found(self.conn().execute("UPDATE accounts SET refreshed_at = ?2 WHERE id = ?1", params![id, at])?)
    }

    pub fn set_standing(&self, id: i64, standing: Standing, until: Option<i64>) -> Result<()> {
        let sql = "UPDATE accounts SET standing = ?2, standing_until = ?3 WHERE id = ?1";
        found(self.conn().execute(sql, params![id, standing.as_str(), until])?)
    }

    pub fn set_status(
        &self,
        id: i64,
        status: AccountStatus,
        checked_at: i64,
        username: Option<&str>,
        display_name: Option<&str>,
    ) -> Result<()> {
        let sql = "UPDATE accounts SET status = ?2, status_checked_at = ?3, username = COALESCE(?4, username), \
             display_name = COALESCE(?5, display_name), updated_at = ?6 WHERE id = ?1";
        found(self.conn().execute(sql, params![id, status.as_str(), checked_at, username, display_name, now_ms()])?)
    }

    pub fn reorder_accounts(&self, ids: &[i64]) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let current: Vec<i64> = tx
            .prepare("SELECT id FROM accounts ORDER BY sort_order, id")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut order: Vec<i64> = Vec::with_capacity(current.len());
        for id in ids.iter().chain(&current) {
            if current.contains(id) && !order.contains(id) {
                order.push(*id);
            }
        }
        for (i, id) in order.iter().enumerate() {
            tx.execute("UPDATE accounts SET sort_order = ?1 WHERE id = ?2", params![i as i64, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_accounts(&self, ids: &[i64]) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        for id in ids {
            tx.execute(
                "DELETE FROM cache WHERE key IN \
                 (SELECT 'info:' || user_id FROM accounts WHERE id = ?1 \
                  UNION ALL SELECT 'headshot:' || user_id FROM accounts WHERE id = ?1 \
                  UNION ALL SELECT 'value:' || user_id FROM accounts WHERE id = ?1)",
                [id],
            )?;
            // SQLite reuses a deleted highest id: remember it so an id never returns.
            tx.execute(
                "INSERT INTO settings (key, value) VALUES ('last_account_id', ?1) ON CONFLICT (key) \
                 DO UPDATE SET value = MAX(CAST(value AS INTEGER), ?1)",
                [id],
            )?;
            tx.execute("UPDATE favourites SET account_ids = (SELECT json_group_array(value) FROM json_each(account_ids) WHERE value <> ?1)", [id])?;
            tx.execute("DELETE FROM events WHERE stream = 'activity' AND account_id = ?1", [id])?;
            tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn groups(&self) -> Result<Vec<Group>> {
        let c = self.conn();
        let mut st = c.prepare(&format!("{GROUP_SELECT} ORDER BY sort_order, id"))?;
        Ok(st.query_map([], group_row)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_group(&self, g: &GroupInput) -> Result<Group> {
        let c = self.conn();
        let id = write_group(&c, g.id, &g.name, g.color.as_deref())?;
        if let Some(d) = &g.defaults {
            write_group_defaults(&c, id, d)?;
        }
        Ok(c.query_row(&format!("{GROUP_SELECT} WHERE id = ?1"), [id], group_row)?)
    }

    pub fn set_group_defaults(&self, id: i64, d: &GroupDefaults) -> Result<()> {
        write_group_defaults(&self.conn(), id, d)
    }

    pub fn effective(&self, id: i64) -> Result<AccountSummary> {
        Ok(with_group_defaults(self.account(id)?, &self.groups()?))
    }

    /// SQLite gives a removed group's id to the next group made, so the favourites naming it drop it.
    pub fn remove_group(&self, id: i64) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute("DELETE FROM groups WHERE id = ?1", [id])?;
        let with_options: Vec<(i64, String)> = {
            let mut st = tx.prepare("SELECT id, options FROM favourites WHERE options IS NOT NULL")?;
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
        };
        for (favourite, json) in with_options {
            let Ok(mut o) = serde_json::from_str::<crate::model::FavouriteOptions>(&json) else { continue };
            if o.group_ids.contains(&id) {
                o.group_ids.retain(|g| *g != id);
                let json = (o != Default::default()).then(|| serde_json::to_string(&o)).transpose().map_err(|e| AppError::Internal(e.to_string()))?;
                tx.execute("UPDATE favourites SET options = ?2 WHERE id = ?1", params![favourite, json])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear_group_overrides(&self, group_id: i64) -> Result<u32> {
        let g = self.groups()?.into_iter().find(|g| g.id == group_id).ok_or(AppError::NotFound)?;
        let d = &g.defaults;
        let mut sets = Vec::new();
        if d.fps_cap.is_some() {
            sets.push("fps_cap = NULL");
        }
        if d.launch_args.is_some() {
            sets.push("launch_args = NULL");
        }
        if d.client.is_some() {
            sets.push("client_limits = NULL");
        }
        if d.full_quality.is_some() {
            sets.push("full_quality = 0");
        }
        if d.allow_disconnect.is_some() {
            sets.push("allow_disconnect = 0");
        }
        if d.rejoin_same_server.is_some() {
            sets.push("rejoin_same_server = 0");
        }
        if d.discord_muted.is_some() {
            sets.push("discord_muted = 0");
        }
        if sets.is_empty() {
            return Ok(0);
        }
        let sql = format!(
            "UPDATE accounts SET {}, updated_at = ?2 WHERE id IN (SELECT account_id FROM account_groups WHERE group_id = ?1)",
            sets.join(", ")
        );
        let n = self.conn().execute(&sql, params![group_id, now_ms()])?;
        Ok(n as u32)
    }

    pub fn group_by_name_or_create(&self, name: &str, color: Option<&str>) -> Result<i64> {
        let c = self.conn();
        let sql = "SELECT id FROM groups WHERE name = ?1";
        match c.query_row(sql, [name.trim()], |r| r.get(0)).optional()? {
            Some(id) => Ok(id),
            None => write_group(&c, None, name, color),
        }
    }

    pub fn set_account_groups(&self, account_id: i64, group_ids: &[i64]) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        found(tx.execute("UPDATE accounts SET updated_at = ?2 WHERE id = ?1", [account_id, now_ms()])?)?;
        replace_groups(&tx, account_id, group_ids)?;
        tx.commit()?;
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        if let Some(cached) = self.settings_cache.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok((**cached).clone());
        }
        let c = self.writer();
        if let Some(cached) = self.settings_cache.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
            return Ok((**cached).clone());
        }
        let sql = "SELECT value FROM settings WHERE key = 'settings'";
        let json: Option<String> = c.query_row(sql, [], |r| r.get(0)).optional()?;
        // A serde error can quote the JSON, which may hold secrets.
        let parsed: Settings = json
            .and_then(|j| {
                serde_json::from_str(&j)
                    .inspect_err(|e| {
                        log::error!("stored settings are corrupt ({:?} at {}:{}); keeping what can be read", e.classify(), e.line(), e.column())
                    })
                    .ok()
                    .or_else(|| readable_settings(&j))
            })
            .unwrap_or_default();
        *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(parsed.clone()));
        Ok(parsed)
    }

    pub fn settings_change(&self) -> MutexGuard<'_, ()> {
        self.settings_change.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s).map_err(|e| AppError::Internal(e.to_string()))?;
        let c = self.writer();
        c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('settings', ?1)", [json])?;
        *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(s.clone()));
        Ok(())
    }

    pub fn setting_value(&self, key: &str) -> Result<Option<String>> {
        Ok(self.reader().query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting_value(&self, key: &str, value: Option<&str>) -> Result<()> {
        let c = self.writer();
        match value {
            Some(v) => c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", params![key, v])?,
            None => c.execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        if key == "settings" {
            *self.settings_cache.write().unwrap_or_else(|e| e.into_inner()) = None;
        }
        Ok(())
    }

    pub fn blob(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.reader().query_row("SELECT data FROM blobs WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_blob(&self, key: &str, data: Option<&[u8]>) -> Result<()> {
        match data {
            Some(d) => self.writer().execute("INSERT OR REPLACE INTO blobs (key, data) VALUES (?1, ?2)", params![key, d])?,
            None => self.writer().execute("DELETE FROM blobs WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    pub fn favourites(&self) -> Result<Vec<FavouriteRow>> {
        let c = self.reader();
        let mut st = c.prepare("SELECT id, name, target, account_ids, in_tray, sort_order, options FROM favourites ORDER BY sort_order, id")?;
        let rows = st.query_map([], |r| {
            let (id, ids): (i64, String) = (r.get(0)?, r.get(3)?);
            Ok(FavouriteRow {
                id,
                name: r.get(1)?,
                target: r.get(2)?,
                account_ids: serde_json::from_str(&ids)
                    .inspect_err(|e| log::warn!("favourite {id}: corrupt account ids ({e}); using none"))
                    .unwrap_or_default(),
                in_tray: r.get(4)?,
                sort_order: r.get(5)?,
                options: r
                    .get::<_, Option<String>>(6)?
                    .and_then(|j| serde_json::from_str(&j).inspect_err(|e| log::warn!("favourite {id}: options unreadable ({e}); using the defaults")).ok())
                    .unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_favourite_options(&self, id: i64, options: &crate::model::FavouriteOptions) -> Result<()> {
        let json = if *options == Default::default() { None } else { Some(serde_json::to_string(options).map_err(|e| AppError::Internal(e.to_string()))?) };
        found(self.conn().execute("UPDATE favourites SET options = ?2 WHERE id = ?1", params![id, json])?)
    }

    pub fn save_favourite(&self, id: Option<i64>, name: &str, target: &[u8], account_ids: &[i64], in_tray: bool) -> Result<i64> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(AppError::Invalid(tr!("Favourite names need 1 to 60 characters.")));
        }
        let ids = serde_json::to_string(account_ids).map_err(|e| AppError::Internal(e.to_string()))?;
        let c = self.conn();
        match id {
            Some(id) => {
                let n = c.execute(
                    "UPDATE favourites SET name = ?2, target = ?3, account_ids = ?4, in_tray = ?5 WHERE id = ?1",
                    params![id, name, target, ids, in_tray],
                )?;
                if n == 0 {
                    return Err(AppError::NotFound);
                }
                Ok(id)
            }
            None => Ok(c.query_row(
                "INSERT INTO favourites (name, target, account_ids, in_tray, sort_order) \
                 VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM favourites)) RETURNING id",
                params![name, target, ids, in_tray],
                |r| r.get(0),
            )?),
        }
    }

    pub fn remove_favourite(&self, id: i64) -> Result<()> {
        self.conn().execute("DELETE FROM favourites WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn reorder_favourites(&self, ids: &[i64]) -> Result<()> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let rest: Vec<i64> = {
            let mut st = tx.prepare("SELECT id FROM favourites ORDER BY sort_order, id")?;
            let all = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>()?;
            all.into_iter().filter(|id| !ids.contains(id)).collect()
        };
        for (i, id) in ids.iter().chain(rest.iter()).enumerate() {
            tx.execute("UPDATE favourites SET sort_order = ?2 WHERE id = ?1", params![id, i as i64])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn add_server(&self, account_id: i64, v: &ServerVisit) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let latest: Option<String> = tx
            .query_row("SELECT job_id FROM server_history WHERE account_id = ?1 ORDER BY id DESC LIMIT 1", [account_id], |r| r.get(0))
            .optional()?;
        if latest.as_deref() != Some(&v.job_id) {
            tx.execute(
                "INSERT INTO server_history (account_id, place_id, job_id, private, joined_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![account_id, v.place_id, v.job_id, v.private, v.joined_at],
            )?;
            tx.execute(
                "DELETE FROM server_history WHERE account_id = ?1 AND id NOT IN \
                 (SELECT id FROM server_history WHERE account_id = ?1 ORDER BY id DESC LIMIT ?2)",
                params![account_id, MAX_SERVERS],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn servers_since(&self, place_id: i64, since: i64) -> Result<Vec<String>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT DISTINCT job_id FROM server_history WHERE place_id = ?1 AND joined_at >= ?2")?;
        Ok(st.query_map([place_id, since], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn servers(&self, account_id: i64) -> Result<Vec<ServerVisit>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT place_id, job_id, private, joined_at FROM server_history WHERE account_id = ?1 ORDER BY id DESC")?;
        let rows = st.query_map([account_id], |r| Ok(ServerVisit { place_id: r.get(0)?, job_id: r.get(1)?, private: r.get(2)?, joined_at: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn recent_servers(&self) -> Result<Vec<PlayedServer>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT place_id, job_id, MAX(private), MAX(joined_at), group_concat(DISTINCT account_id) FROM server_history \
             GROUP BY place_id, job_id ORDER BY MAX(joined_at) DESC, MAX(id) DESC LIMIT 30",
        )?;
        let rows = st.query_map([], |r| {
            let ids: String = r.get(4)?;
            Ok(PlayedServer {
                place_id: r.get(0)?,
                job_id: r.get(1)?,
                private: r.get(2)?,
                joined_at: r.get(3)?,
                account_ids: ids.split(',').filter_map(|s| s.parse().ok()).collect(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_playtime(&self, rows: &[(i64, i64, i64)], at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for (account_id, place_id, ms) in rows {
            tx.execute(
                "INSERT INTO playtime (account_id, place_id, ms, last_played) \
                 SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM accounts WHERE id = ?1) \
                 ON CONFLICT (account_id, place_id) DO UPDATE SET ms = ms + excluded.ms, last_played = MAX(last_played, excluded.last_played)",
                params![account_id, place_id, ms, at],
            )?;
            tx.execute(
                "INSERT INTO playtime_days (account_id, day, ms) \
                 SELECT ?1, CAST(strftime('%Y%m%d', ?3 / 1000, 'unixepoch', 'localtime') AS INTEGER), ?2 \
                 WHERE EXISTS (SELECT 1 FROM accounts WHERE id = ?1) \
                 ON CONFLICT (account_id, day) DO UPDATE SET ms = ms + excluded.ms",
                params![account_id, ms, at],
            )?;
        }
        tx.execute(
            "DELETE FROM playtime_days WHERE day < CAST(strftime('%Y%m%d', ?1 / 1000 - ?2 * 86400, 'unixepoch', 'localtime') AS INTEGER)",
            params![at, PLAYTIME_DAYS],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn playtime_days(&self) -> Result<Vec<PlaytimeDay>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT account_id, day, ms FROM playtime_days ORDER BY day, account_id")?;
        let rows = st.query_map([], |r| Ok(PlaytimeDay { account_id: r.get(0)?, day: r.get(1)?, ms: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn crash_cells(&self) -> Result<Vec<[String; 7]>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT COALESCE(strftime('%Y-%m-%d %H:%M:%S', c.at / 1000, 'unixepoch', 'localtime'), ''), a.username, c.kind, \
             CAST(c.uptime_ms / 1000 AS TEXT), COALESCE(CAST(c.place_id AS TEXT), ''), COALESCE(c.reason, ''), COALESCE(c.verdict, '') \
             FROM crashes c JOIN accounts a ON a.id = c.account_id ORDER BY c.id DESC",
        )?;
        let rows = st.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?]))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn playtime_day_cells(&self) -> Result<Vec<[String; 3]>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT printf('%04d-%02d-%02d', d.day / 10000, d.day / 100 % 100, d.day % 100), a.username, CAST(CAST(ROUND(d.ms / 60000.0) AS INTEGER) AS TEXT) \
             FROM playtime_days d JOIN accounts a ON a.id = d.account_id ORDER BY d.day, a.sort_order",
        )?;
        let rows = st.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn set_crash_verdict(&self, instance_id: &str, verdict: &str) -> Result<()> {
        self.conn().execute(
            "UPDATE crashes SET verdict = ?2 WHERE id = (SELECT MAX(id) FROM crashes WHERE instance_id = ?1)",
            params![instance_id, verdict],
        )?;
        Ok(())
    }

    pub fn playtime(&self) -> Result<Vec<PlaytimeRow>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT account_id, place_id, ms, last_played FROM playtime ORDER BY ms DESC")?;
        let rows = st.query_map([], |r| Ok(PlaytimeRow { account_id: r.get(0)?, place_id: r.get(1)?, ms: r.get(2)?, last_played: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_crash(&self, c: &NewCrash) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO crashes (instance_id, account_id, kind, at, uptime_ms, reason, place_id, log_path) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![c.instance_id, c.account_id, c.kind.as_str(), c.at, c.uptime_ms, c.reason, c.place_id, c.log_path],
        )?;
        tx.execute("DELETE FROM crashes WHERE id NOT IN (SELECT id FROM crashes ORDER BY id DESC LIMIT ?1)", [MAX_CRASHES])?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_event(&self, e: &NewEvent) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO events (stream, at, account_id, instance_id, kind, detail) VALUES ('activity', ?1, ?2, ?3, ?4, ?5)",
            params![e.at, e.account_id, e.instance_id, e.kind.as_str(), e.detail],
        )?;
        tx.execute("DELETE FROM events WHERE stream = 'activity' AND at < ?1", [e.at - ACTIVITY_MS])?;
        tx.commit()?;
        Ok(())
    }

    pub fn events(&self, since: i64) -> Result<Vec<ActivityEvent>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT id, at, account_id, instance_id, kind, detail FROM events \
             WHERE stream = 'activity' AND at >= ?1 ORDER BY at DESC, id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![since, MAX_ACTIVITY_ROWS], |r| {
            let kind: String = r.get(4)?;
            let Some(kind) = ActivityKind::parse(&kind) else { return Ok(None) };
            Ok(Some(ActivityEvent { id: r.get(0)?, at: r.get(1)?, account_id: r.get(2)?, instance_id: r.get(3)?, kind, detail: r.get(5)? }))
        })?;
        Ok(rows.filter_map(Result::transpose).collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_security_event(&self, kind: SecurityEventKind, account_id: Option<i64>, detail: Option<&str>, at: i64) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO events (stream, at, account_id, kind, detail) VALUES ('security', ?1, ?2, ?3, ?4)",
            params![at, account_id, kind.as_str(), detail],
        )?;
        tx.execute(
            "DELETE FROM events WHERE stream = 'security' AND id NOT IN (SELECT id FROM events WHERE stream = 'security' ORDER BY id DESC LIMIT ?1)",
            [MAX_SECURITY_EVENTS],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn add_tuner_event(&self, kind: &str, detail: &str, at: i64) -> Result<i64> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("INSERT INTO events (stream, at, kind, detail) VALUES ('tuner', ?1, ?2, ?3)", params![at, kind, detail])?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "DELETE FROM events WHERE stream = 'tuner' AND id NOT IN (SELECT id FROM events WHERE stream = 'tuner' ORDER BY id DESC LIMIT ?1)",
            [MAX_TUNER_EVENTS],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn tuner_events(&self, before_id: Option<i64>, limit: u32) -> Result<Vec<(i64, String)>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, detail FROM events WHERE stream = 'tuner' AND id < ?1 AND detail IS NOT NULL ORDER BY id DESC LIMIT ?2")?;
        let rows = st.query_map(params![before_id.unwrap_or(i64::MAX), limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn security_events(&self) -> Result<Vec<SecurityEvent>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, at, account_id, kind, detail FROM events WHERE stream = 'security' ORDER BY id DESC")?;
        let rows = st.query_map([], |r| {
            let kind: String = r.get(3)?;
            let Some(kind) = SecurityEventKind::parse(&kind) else { return Ok(None) };
            Ok(Some(SecurityEvent { id: r.get(0)?, at: r.get(1)?, account_id: r.get(2)?, kind, detail: r.get(4)? }))
        })?;
        Ok(rows.filter_map(Result::transpose).collect::<rusqlite::Result<_>>()?)
    }

    pub fn event_cells(&self) -> Result<Vec<[String; 5]>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT COALESCE(strftime('%Y-%m-%d %H:%M:%S', e.at / 1000, 'unixepoch', 'localtime'), ''), COALESCE(a.username, ''), e.kind, \
             COALESCE(e.instance_id, ''), COALESCE(e.detail, '') \
             FROM events e LEFT JOIN accounts a ON a.id = e.account_id WHERE e.stream = 'activity' ORDER BY e.at DESC, e.id DESC",
        )?;
        let rows = st.query_map([], |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?]))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn crashes(&self) -> Result<Vec<Crash>> {
        let c = self.reader();
        let mut st = c.prepare(
            "SELECT id, instance_id, account_id, kind, at, uptime_ms, reason, place_id, log_path IS NOT NULL, verdict \
             FROM crashes ORDER BY id DESC",
        )?;
        let rows = st.query_map([], |r| {
            let reason: Option<String> = r.get(6)?;
            Ok(Crash {
                id: r.get(0)?,
                instance_id: r.get(1)?,
                account_id: r.get(2)?,
                kind: {
                    let s: String = r.get(3)?;
                    let kind = CrashKind::parse(&s);
                    if kind.as_str() != s {
                        log::debug!("unknown crash kind {s:?}");
                    }
                    kind
                },
                at: r.get(4)?,
                uptime_ms: r.get(5)?,
                place_id: r.get(7)?,
                has_log: r.get(8)?,
                verdict: r.get(9)?,
                advice: reason.as_deref().and_then(crate::instances::reasons::advice),
                reason,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn crash_log(&self, id: i64) -> Result<String> {
        let path: Option<String> = self.reader().query_row("SELECT log_path FROM crashes WHERE id = ?1", [id], |r| r.get(0))?;
        path.ok_or(AppError::NotFound)
    }

    pub fn cache_get(&self, key: &str, max_age_ms: i64, now: i64) -> Result<Option<(String, i64)>> {
        Ok(self
            .reader()
            .query_row(
                "SELECT value, fetched_at FROM cache WHERE key = ?1 AND fetched_at >= ?2",
                params![key, now - max_age_ms],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?)
    }

    pub fn accounts_cached(&self, prefix: &str, only: Option<&[i64]>) -> Result<Vec<AccountCacheRow>> {
        let only = only.map(serde_json::to_string).transpose().map_err(|e| AppError::Internal(e.to_string()))?;
        let c = self.reader();
        let mut st = c.prepare(
            "SELECT a.id, a.user_id, c.value, c.fetched_at FROM accounts a LEFT JOIN cache c ON c.key = ?1 || a.user_id \
             WHERE ?2 IS NULL OR a.id IN (SELECT value FROM json_each(?2)) \
             ORDER BY a.is_main DESC, a.sort_order, a.id",
        )?;
        let rows = st.query_map(params![prefix, only], |r| {
            let cached = match (r.get::<_, Option<String>>(2)?, r.get::<_, Option<i64>>(3)?) {
                (Some(value), Some(at)) => Some((value, at)),
                _ => None,
            };
            Ok((r.get(0)?, r.get(1)?, cached))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn cache_put(&self, key: &str, value: &str, fetched_at: i64) -> Result<()> {
        self.writer().execute(
            "INSERT OR REPLACE INTO cache (key, value, fetched_at) VALUES (?1, ?2, ?3)",
            params![key, value, fetched_at],
        )?;
        Ok(())
    }

    pub fn prune_cache(&self, now: i64) -> Result<usize> {
        const DAY_MS: i64 = 24 * 3_600_000;
        let c = self.conn();
        let mut gone = 0;
        for (from, to) in [("player:", "player;"), ("gamestats:", "gamestats;"), ("search:", "search;")] {
            gone += c.execute("DELETE FROM cache WHERE key >= ?1 AND key < ?2 AND fetched_at < ?3", params![from, to, now - DAY_MS])?;
        }
        gone += c.execute(
            "DELETE FROM cache WHERE key >= 'value:' AND key < 'value;' \
             AND CAST(substr(key, 7) AS INTEGER) NOT IN (SELECT user_id FROM accounts) AND fetched_at < ?1",
            [now - 30 * DAY_MS],
        )?;
        Ok(gone)
    }

    pub fn save_tracked(&self, rows: &[(String, String)]) -> Result<()> {
        let mut conn = self.writer();
        {
            let last = self.last_tracked.lock().unwrap_or_else(|e| e.into_inner());
            if last.as_deref() == Some(rows) {
                return Ok(());
            }
        }
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM tracked", [])?;
        {
            let mut st = tx.prepare_cached("INSERT INTO tracked (instance_id, data) VALUES (?1, ?2)")?;
            for (id, data) in rows {
                st.execute(params![id, data])?;
            }
        }
        tx.commit()?;
        *self.last_tracked.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows.to_vec());
        Ok(())
    }

    pub fn tracked(&self) -> Result<Vec<String>> {
        let c = self.reader();
        let mut st = c.prepare("SELECT data FROM tracked")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remote_devices(&self) -> Result<Vec<RemoteDeviceRow>> {
        let c = self.conn();
        let mut st = c.prepare(
            "SELECT id, label, pubkey, room_token, role, created_at, last_seen_at \
             FROM remote_devices ORDER BY created_at DESC",
        )?;
        let rows = st.query_map([], |r| {
            let role_str: String = r.get(4)?;
            let role = parse_remote_role(&role_str);
            Ok(RemoteDeviceRow {
                id: r.get(0)?,
                label: r.get(1)?,
                pubkey: r.get(2)?,
                room_token: r.get(3)?,
                role,
                created_at: r.get(5)?,
                last_seen_at: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remote_device(&self, id: &str) -> Result<Option<RemoteDeviceRow>> {
        let c = self.conn();
        let row = c
            .query_row(
                "SELECT id, label, pubkey, room_token, role, created_at, last_seen_at FROM remote_devices WHERE id = ?1",
                [id],
                |r| {
                    let role_str: String = r.get(4)?;
                    let role = parse_remote_role(&role_str);
                    Ok(RemoteDeviceRow {
                        id: r.get(0)?,
                        label: r.get(1)?,
                        pubkey: r.get(2)?,
                        room_token: r.get(3)?,
                        role,
                        created_at: r.get(5)?,
                        last_seen_at: r.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn remote_device_insert(&self, d: &RemoteDeviceRow, pending_ms: i64, replaces: &[String]) -> Result<()> {
        let role_str = match d.role {
            RemoteRole::Control => "control",
            RemoteRole::Readonly => "readonly",
        };
        let replaces = (!replaces.is_empty()).then(|| replaces.join(" "));
        self.conn().execute(
            "INSERT INTO remote_devices (id, label, pubkey, room_token, role, created_at, last_seen_at, pending_ms, replaces) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![d.id, d.label, d.pubkey, d.room_token, role_str, d.created_at, d.last_seen_at, pending_ms, replaces],
        )?;
        Ok(())
    }

    pub fn remote_device_set_push(&self, id: &str, push: Option<&str>) -> Result<bool> {
        Ok(self.conn().execute("UPDATE remote_devices SET push = ?1 WHERE id = ?2", params![push, id])? > 0)
    }

    pub fn remote_device_pushes(&self) -> Result<Vec<(String, String)>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id, push FROM remote_devices WHERE push IS NOT NULL")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remote_device_remove(&self, id: &str) -> Result<bool> {
        let n = self.conn().execute("DELETE FROM remote_devices WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    pub fn remote_device_update(&self, id: &str, label: Option<&str>, role: Option<RemoteRole>) -> Result<bool> {
        let c = self.conn();
        let mut changed = 0;
        if let Some(lbl) = label {
            let clean: String = lbl.trim().chars().take(64).collect();
            if !clean.is_empty() {
                changed += c.execute("UPDATE remote_devices SET label = ?1 WHERE id = ?2", params![clean, id])?;
            }
        }
        if let Some(r) = role {
            let role_str = match r {
                RemoteRole::Control => "control",
                RemoteRole::Readonly => "readonly",
            };
            changed += c.execute("UPDATE remote_devices SET role = ?1 WHERE id = ?2", params![role_str, id])?;
        }
        Ok(changed > 0)
    }

    pub fn remote_device_touch_seen(&self, id: &str, at: i64) -> Result<Option<FirstSession>> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        let pending: Option<Option<String>> =
            tx.query_row("SELECT replaces FROM remote_devices WHERE id = ?1 AND pending_ms IS NOT NULL", [id], |r| r.get(0)).optional()?;
        tx.execute("UPDATE remote_devices SET last_seen_at = ?1, pending_ms = NULL, replaces = NULL WHERE id = ?2", params![at, id])?;
        let mut replaced = Vec::new();
        for old in pending.iter().flatten().flat_map(|ids| ids.split_whitespace()).filter(|old| *old != id) {
            if tx.execute("DELETE FROM remote_devices WHERE id = ?1", [old])? > 0 {
                replaced.push(old.to_owned());
            }
        }
        tx.commit()?;
        Ok(pending.map(|_| FirstSession { replaced }))
    }

    pub fn remote_pending_ids(&self) -> Result<Vec<String>> {
        let c = self.conn();
        let mut st = c.prepare("SELECT id FROM remote_devices WHERE pending_ms IS NOT NULL")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remote_devices_spend_pending(&self, ms: i64) -> Result<Vec<String>> {
        let mut c = self.conn();
        let tx = c.transaction()?;
        tx.execute("UPDATE remote_devices SET pending_ms = pending_ms - ?1 WHERE pending_ms IS NOT NULL", [ms])?;
        let labels = tx
            .prepare("DELETE FROM remote_devices WHERE pending_ms <= 0 RETURNING label")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        tx.commit()?;
        Ok(labels)
    }
}

fn parse_remote_role(raw: &str) -> RemoteRole {
    if raw == "control" { RemoteRole::Control } else { RemoteRole::Readonly }
}

const STEPS: [&str; 26] = [
    include_str!("migrations/001_init.sql"),
    include_str!("migrations/002_account_options.sql"),
    include_str!("migrations/003_crashes.sql"),
    include_str!("migrations/004_discord_mute.sql"),
    include_str!("migrations/005_fps_cap.sql"),
    include_str!("migrations/006_tracked.sql"),
    include_str!("migrations/007_full_quality.sql"),
    include_str!("migrations/008_server_history.sql"),
    include_str!("migrations/009_vault_recovery.sql"),
    include_str!("migrations/010_main_account.sql"),
    include_str!("migrations/011_macros.sql"),
    include_str!("migrations/012_drop_macros.sql"),
    include_str!("migrations/013_custom_flags.sql"),
    include_str!("migrations/014_playtime.sql"),
    include_str!("migrations/015_client_limits.sql"),
    include_str!("migrations/016_favourite_options.sql"),
    include_str!("migrations/017_history.sql"),
    include_str!("migrations/018_group_defaults.sql"),
    include_str!("migrations/019_account_profile.sql"),
    include_str!("migrations/020_remote.sql"),
    include_str!("migrations/021_remote_role_default.sql"),
    include_str!("migrations/022_remote_pending.sql"),
    include_str!("migrations/023_remote_pending_time.sql"),
    include_str!("migrations/024_foundation.sql"),
    include_str!("migrations/025_remote_push.sql"),
    include_str!("migrations/026_blobs.sql"),
];

fn migrations() -> Migrations<'static> {
    Migrations::new(STEPS.iter().map(|s| M::up(s)).collect())
}

const KEEP_SNAPSHOTS: usize = 3;

pub fn snapshot_dir(db: &Path) -> PathBuf {
    db.with_file_name("snapshots")
}

pub fn drop_snapshots(db: &Path) {
    match std::fs::remove_dir_all(snapshot_dir(db)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => log::warn!("database snapshots not deleted: {e}"),
        _ => {}
    }
}

fn export_to(conn: &Connection, file: &Path, to: &Path) -> Result<()> {
    let key = cipher::read_key(file)?;
    let partial = to.with_extension("db.partial");
    let _ = std::fs::remove_file(&partial);
    cipher::export(conn, &partial, &key)?;
    cipher::write_key(&key_path(to), &key)?;
    std::fs::rename(&partial, to)?;
    Ok(())
}

fn snapshot(conn: &Connection, file: &Path, version: i64) -> Result<()> {
    let dir = snapshot_dir(file);
    std::fs::create_dir_all(&dir)?;
    let to = dir.join(format!("roalt-v{version}-{}.db", crate::cookie_export::stamp(crate::cookie_export::local_now())));
    export_to(conn, file, &to)?;
    log::info!("database snapshot before migrating: {}", to.display());
    let names: Vec<String> = std::fs::read_dir(&dir)?.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    for name in stale_snapshots(&names, KEEP_SNAPSHOTS) {
        let old = dir.join(&name);
        if let Err(e) = std::fs::remove_file(&old).and_then(|()| std::fs::remove_file(key_path(&old))) {
            log::warn!("old database snapshot {name} not deleted: {e}");
        }
    }
    Ok(())
}

fn stale_snapshots(names: &[String], keep: usize) -> Vec<String> {
    let mut snaps: Vec<&String> = names.iter().filter(|n| n.starts_with("roalt-v") && n.ends_with(".db")).collect();
    snaps.sort_by_key(|n| n.splitn(3, '-').nth(2).unwrap_or_default().to_owned());
    let stale = snaps.len().saturating_sub(keep);
    snaps.into_iter().take(stale).cloned().collect()
}

fn write_recovery(c: &Connection, r: &RecoveryRecord) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO vault_recovery (id, wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p) \
         VALUES (1, ?1, ?2, ?3, ?4, ?5)",
        params![r.wrapped_key, r.kdf.salt, r.kdf.m_kib, r.kdf.t, r.kdf.p],
    )?;
    Ok(())
}

/// The old data-key wrap stays in the database files until a WAL checkpoint.
fn flush_old_wraps(c: &Connection) -> Result<()> {
    match c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get::<_, i64>(0)) {
        Ok(0) => {}
        Ok(_) => log::warn!("database journal not flushed after a vault change: busy"),
        Err(e) => log::warn!("database journal not flushed after a vault change: {e}"),
    }
    Ok(())
}

fn account_row(r: &Row) -> rusqlite::Result<AccountSummary> {
    let groups: Option<String> = r.get(8)?;
    Ok(AccountSummary {
        id: r.get(0)?,
        user_id: r.get(1)?,
        username: r.get(2)?,
        display_name: r.get(3)?,
        alias: r.get(4)?,
        notes: r.get(5)?,
        favourite: r.get(6)?,
        sort_order: r.get(7)?,
        group_ids: groups.map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default(),
        status: {
            let s: String = r.get(9)?;
            let status = AccountStatus::parse(&s);
            if status.as_str() != s {
                log::debug!("unknown account status {s:?}");
            }
            status
        },
        status_checked_at: r.get(10)?,
        created_at: r.get(11)?,
        allow_disconnect: r.get(12)?,
        launch_args: r.get(13)?,
        discord_muted: r.get(14)?,
        fps_cap: r.get(15)?,
        full_quality: r.get(16)?,
        main: r.get(17)?,
        custom_flags: {
            let json: Option<String> = r.get(18)?;
            json.and_then(|j| serde_json::from_str(&j).inspect_err(|e| log::warn!("account custom flags unreadable, none used: {e}")).ok()).unwrap_or_default()
        },
        client_limits: {
            let json: Option<String> = r.get(19)?;
            json.and_then(|j| serde_json::from_str(&j).inspect_err(|e| log::warn!("account client limits unreadable, none used: {e}")).ok())
        },
        profile: {
            let json: Option<String> = r.get(20)?;
            json.and_then(|j| serde_json::from_str(&j).inspect_err(|e| log::warn!("account profile unreadable, none used: {e}")).ok())
        },
        refreshed_at: r.get(21)?,
        standing: Standing::parse(&r.get::<_, String>(22)?),
        standing_until: r.get(23)?,
        rejoin_same_server: r.get(24)?,
    })
}

fn group_row(r: &Row) -> rusqlite::Result<Group> {
    let defaults = r.get::<_, Option<String>>(4)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
    Ok(Group { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, sort_order: r.get(3)?, defaults })
}

fn found(changed: usize) -> Result<()> {
    if changed == 0 { Err(AppError::NotFound) } else { Ok(()) }
}

fn invalid(msg: impl Into<String>) -> AppError {
    AppError::Invalid(msg.into())
}

fn color(c: Option<&str>) -> Result<Option<String>> {
    match c.map(str::trim) {
        None | Some("") => Ok(None),
        Some(c) if c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Some(c.to_ascii_lowercase()))
        }
        Some(_) => Err(invalid(tr!("Colour must look like #a1b2c3."))),
    }
}

fn readable_settings(json: &str) -> Option<Settings> {
    let stored: serde_json::Map<String, serde_json::Value> = serde_json::from_str(json).ok()?;
    let mut good = serde_json::to_value(Settings::default()).ok()?;
    for (k, v) in stored {
        let mut next = good.clone();
        next[&k] = v;
        if serde_json::from_value::<Settings>(next.clone()).is_ok() {
            good = next;
        } else {
            log::warn!("setting {k} unreadable: using its default");
        }
    }
    serde_json::from_value(good).ok()
}

pub fn check_meta(m: &AccountMeta) -> Result<()> {
    if m.alias.trim().chars().count() > MAX_ALIAS {
        return Err(invalid(tr!("Alias can be at most {max} characters.", max = MAX_ALIAS)));
    }
    if m.notes.chars().count() > MAX_NOTES {
        return Err(invalid(tr!("Notes can be at most {max} characters.", max = MAX_NOTES)));
    }
    Ok(())
}

fn write_meta(c: &Connection, id: i64, m: &AccountMeta) -> Result<()> {
    check_meta(m)?;
    let alias = m.alias.trim();
    let sql = "UPDATE accounts SET alias = ?2, notes = ?3, favourite = ?4, updated_at = ?5 WHERE id = ?1";
    found(c.execute(sql, params![id, alias, m.notes, m.favourite, now_ms()])?)
}

fn replace_groups(c: &Connection, account_id: i64, group_ids: &[i64]) -> Result<()> {
    c.execute("DELETE FROM account_groups WHERE account_id = ?1", [account_id])?;
    for &gid in group_ids {
        let exists: bool = c.query_row("SELECT EXISTS (SELECT 1 FROM groups WHERE id = ?1)", [gid], |r| r.get(0))?;
        if !exists {
            return Err(invalid(tr!("That group no longer exists.")));
        }
        c.execute("INSERT OR IGNORE INTO account_groups (account_id, group_id) VALUES (?1, ?2)", [account_id, gid])?;
    }
    Ok(())
}

pub fn with_group_defaults(mut a: AccountSummary, groups: &[Group]) -> AccountSummary {
    let mine: Vec<&GroupDefaults> = groups.iter().filter(|g| a.group_ids.contains(&g.id)).map(|g| &g.defaults).collect();
    let switch = |own: bool, of: fn(&GroupDefaults) -> Option<bool>| own || mine.iter().find_map(|d| of(d)).unwrap_or(false);
    a.full_quality = switch(a.full_quality, |d| d.full_quality);
    a.discord_muted = switch(a.discord_muted, |d| d.discord_muted);
    a.allow_disconnect = switch(a.allow_disconnect, |d| d.allow_disconnect);
    a.rejoin_same_server = switch(a.rejoin_same_server, |d| d.rejoin_same_server);
    a.fps_cap = a.fps_cap.or_else(|| mine.iter().find_map(|d| d.fps_cap));
    a.launch_args = a.launch_args.or_else(|| mine.iter().find_map(|d| d.launch_args.clone()));
    a.client_limits = a.client_limits.or_else(|| mine.iter().find_map(|d| d.client));
    a
}

fn write_group_defaults(c: &Connection, id: i64, d: &GroupDefaults) -> Result<()> {
    let d = GroupDefaults {
        fps_cap: d.fps_cap.filter(|f| *f > 0),
        launch_args: d.launch_args.as_deref().map(str::trim).filter(|a| !a.is_empty()).map(str::to_owned),
        client: d.client.filter(|p| *p != Default::default()),
        ..d.clone()
    };
    let json = (d != GroupDefaults::default()).then(|| serde_json::to_string(&d)).transpose().map_err(|e| AppError::Internal(e.to_string()))?;
    found(c.execute("UPDATE groups SET defaults = ?2 WHERE id = ?1", params![id, json])?)
}

fn write_group(c: &Connection, id: Option<i64>, name: &str, color_in: Option<&str>) -> Result<i64> {
    let name = name.trim();
    if !(1..=MAX_GROUP_NAME).contains(&name.chars().count()) {
        return Err(invalid(tr!("Group names need 1 to {max} characters.", max = MAX_GROUP_NAME)));
    }
    let color = color(color_in)?;
    let sql = "SELECT EXISTS (SELECT 1 FROM groups WHERE name = ?1 AND id IS NOT ?2)";
    if c.query_row(sql, params![name, id], |r| r.get::<_, bool>(0))? {
        return Err(invalid(tr!("A group called \"{name}\" already exists.", name = name)));
    }
    match id {
        None => {
            let sql = "INSERT INTO groups (name, color, sort_order) \
                 VALUES (?1, ?2, (SELECT COALESCE(MAX(sort_order) + 1, 0) FROM groups)) RETURNING id";
            Ok(c.query_row(sql, params![name, color], |r| r.get(0))?)
        }
        Some(id) => {
            found(c.execute("UPDATE groups SET name = ?2, color = ?3 WHERE id = ?1", params![id, name, color])?)?;
            Ok(id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_roles_fail_closed_and_paired_ids_are_never_overwritten() {
        assert_eq!(parse_remote_role("control"), RemoteRole::Control);
        for raw in ["readonly", "Control", "viewer", ""] {
            assert_eq!(parse_remote_role(raw), RemoteRole::Readonly);
        }
        let db = Db::open_in_memory().unwrap();
        let row = |token: &str, role| RemoteDeviceRow {
            id: "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee".into(),
            label: "Phone".into(),
            pubkey: vec![4; 65],
            room_token: token.into(),
            role,
            created_at: 1,
            last_seen_at: None,
        };
        db.remote_device_insert(&row("first", RemoteRole::Readonly), i64::MAX, &[]).unwrap();
        assert!(db.remote_device_insert(&row("second", RemoteRole::Control), i64::MAX, &[]).is_err());
        let kept = db.remote_device("aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee").unwrap().unwrap();
        assert_eq!((kept.room_token.as_str(), kept.role), ("first", RemoteRole::Readonly));
        db.conn().execute("INSERT INTO remote_devices (id, label, pubkey, room_token, created_at) VALUES ('x', 'l', x'04', 't', 1)", []).unwrap();
        assert_eq!(db.remote_device("x").unwrap().unwrap().role, RemoteRole::Readonly);
    }

    #[test]
    fn a_pending_remote_device_expires_unless_its_first_session_confirms_it() {
        let db = Db::open_in_memory().unwrap();
        let row = |id: &str| RemoteDeviceRow {
            id: id.into(),
            label: "Phone".into(),
            pubkey: vec![4; 65],
            room_token: format!("token-{id}"),
            role: RemoteRole::Readonly,
            created_at: 1,
            last_seen_at: None,
        };
        db.remote_device_insert(&row("old"), i64::MAX, &[]).unwrap();
        assert_eq!(db.remote_device_touch_seen("old", 2).unwrap(), Some(FirstSession { replaced: vec![] }));
        db.remote_device_insert(&row("stale"), 100, &[]).unwrap();
        db.remote_device_insert(&row("held"), 200, &[]).unwrap();
        db.remote_device_insert(&row("new"), i64::MAX, &["old".into()]).unwrap();
        assert_eq!(db.remote_pending_ids().unwrap().len(), 3);
        assert_eq!(db.remote_devices_spend_pending(60).unwrap(), Vec::<String>::new());
        assert_eq!(db.remote_devices_spend_pending(40).unwrap(), ["Phone"], "the time spent adds up");
        assert!(db.remote_device("stale").unwrap().is_none());
        let ids = |db: &Db| {
            let mut ids = db.remote_devices().unwrap().into_iter().map(|d| d.id).collect::<Vec<_>>();
            ids.sort();
            ids
        };
        assert_eq!(ids(&db), ["held", "new", "old"], "the replaced row stays until its replacement is confirmed");
        assert_eq!(db.remote_device_touch_seen("new", 3).unwrap(), Some(FirstSession { replaced: vec!["old".into()] }));
        assert_eq!(ids(&db), ["held", "new"]);
        assert_eq!(db.remote_device_touch_seen("new", 4).unwrap(), None);
        assert_eq!(db.remote_device("new").unwrap().unwrap().last_seen_at, Some(4));
    }

    #[test]
    fn a_device_push_subscription_is_set_cleared_and_goes_with_the_device() {
        let db = Db::open_in_memory().unwrap();
        let row = RemoteDeviceRow {
            id: "d".into(),
            label: "Phone".into(),
            pubkey: vec![4; 65],
            room_token: "t".into(),
            role: RemoteRole::Readonly,
            created_at: 1,
            last_seen_at: None,
        };
        db.remote_device_insert(&row, i64::MAX, &[]).unwrap();
        assert!(db.remote_device_pushes().unwrap().is_empty());
        assert!(db.remote_device_set_push("d", Some("{}")).unwrap());
        assert_eq!(db.remote_device_pushes().unwrap(), [("d".to_owned(), "{}".to_owned())]);
        db.remote_device_set_push("d", None).unwrap();
        assert!(db.remote_device_pushes().unwrap().is_empty());
        db.remote_device_set_push("d", Some("{}")).unwrap();
        db.remote_device_remove("d").unwrap();
        assert!(db.remote_device_pushes().unwrap().is_empty());
        assert!(!db.remote_device_set_push("gone", Some("{}")).unwrap());
    }

    #[test]
    fn a_re_pairing_that_proved_two_old_devices_drops_both_on_its_first_session() {
        let db = Db::open_in_memory().unwrap();
        let row = |id: &str| RemoteDeviceRow {
            id: id.into(),
            label: "Phone".into(),
            pubkey: vec![4; 65],
            room_token: format!("token-{id}"),
            role: RemoteRole::Readonly,
            created_at: 1,
            last_seen_at: None,
        };
        for id in ["a", "b", "other"] {
            db.remote_device_insert(&row(id), i64::MAX, &[]).unwrap();
            db.remote_device_touch_seen(id, 2).unwrap();
        }
        db.remote_device_insert(&row("c"), i64::MAX, &["a".into(), "b".into(), "gone".into()]).unwrap();
        assert_eq!(db.remote_device_touch_seen("c", 3).unwrap(), Some(FirstSession { replaced: vec!["a".into(), "b".into()] }));
        let mut ids = db.remote_devices().unwrap().into_iter().map(|d| d.id).collect::<Vec<_>>();
        ids.sort();
        assert_eq!(ids, ["c", "other"]);
    }

    #[test]
    fn one_bad_setting_keeps_the_others() {
        let v = readable_settings(r#"{"autoLockMinutes":7,"theme":"neon","launchDelayMs":9000}"#).unwrap();
        assert_eq!((v.auto_lock_minutes, v.launch_delay_ms), (7, 9000));
        assert_eq!(v.theme, Settings::default().theme);
    }

    #[test]
    fn a_removed_accounts_id_is_never_used_again() {
        let db = Db::open_in_memory().unwrap();
        let add = |user: i64| {
            db.upsert_account(&NewAccount { user_id: user, username: "u", display_name: "d", cookie: b"x", status: AccountStatus::Unknown, checked_at: None }).unwrap()
        };
        let (a, b) = (add(1), add(2));
        let f = db.save_favourite(None, "f", b"t", &[a, b], false).unwrap();
        db.remove_accounts(&[b]).unwrap();
        assert_eq!(db.favourites().unwrap().iter().find(|x| x.id == f).unwrap().account_ids, [a]);
        let c = add(3);
        assert!(c > b, "{c} after {b}");
        assert_eq!(add(3), c);
    }

    fn add(db: &Db, user_id: i64) -> i64 {
        let name = format!("user{user_id}");
        db.upsert_account(&NewAccount {
            user_id,
            username: &name,
            display_name: &name,
            cookie: b"blob",
            status: AccountStatus::Unknown,
            checked_at: None,
        })
        .unwrap()
    }

    fn group(db: &Db, name: &str) -> i64 {
        db.save_group(&GroupInput { id: None, name: name.into(), color: None, defaults: None }).unwrap().id
    }

    fn order(db: &Db) -> Vec<i64> {
        db.accounts().unwrap().iter().map(|a| a.id).collect()
    }

    fn patch(f: fn(&mut AccountPatch)) -> AccountPatch {
        let mut p = AccountPatch::default();
        f(&mut p);
        p
    }

    fn is_invalid<T>(r: Result<T>) -> bool {
        matches!(r, Err(AppError::Invalid(_)))
    }

    #[test]
    fn opens_migrated_in_memory() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.accounts().unwrap().is_empty());
        assert!(db.groups().unwrap().is_empty());
        assert!(db.vault_record().unwrap().is_none());
    }

    #[test]
    fn a_newer_versions_data_is_named_not_a_storage_error() {
        let conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        match Db::init(conn, None) {
            Err(AppError::Invalid(m)) => assert!(m.contains("newer RoALT"), "{m}"),
            other => panic!("expected the newer-data message, got {:?}", other.map(drop)),
        }
    }

    #[test]
    fn opens_file_in_wal_and_reopens() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("nested").join("roalt.db");
        {
            let db = Db::open(&path).unwrap();
            add(&db, 1);
            let mode: String = db.conn().query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
            assert_eq!(mode, "wal");
        }
        assert_eq!(Db::open(&path).unwrap().accounts().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn copies_itself_while_open() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        let db = Db::open(&dir.join("roalt.db")).unwrap();
        add(&db, 1);
        add(&db, 2);
        let copy = dir.join("moved").join("roalt.db");
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        db.copy_to(&copy, || Ok(())).unwrap();
        add(&db, 3);
        let users = |db: &Db| db.accounts().unwrap().iter().map(|a| a.user_id).collect::<Vec<_>>();
        assert_eq!(users(&Db::open(&copy).unwrap()), [1, 2]);
        assert_eq!(users(&db), [1, 2, 3]);
        assert!(db.copy_to(&copy, || Ok(())).is_err());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaced_key_wrap_leaves_no_trace_on_disk() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("roalt.db");
        let old = b"OLD-DPAPI-WRAP-MARKER-0123456789".to_vec();
        let db = Db::open(&path).unwrap();
        db.save_vault_record(&VaultRecord { mode: VaultMode::Dpapi, wrapped_key: old.clone(), kdf: None }).unwrap();
        add(&db, 1);
        let master = VaultRecord {
            mode: VaultMode::Master,
            wrapped_key: vec![9; 64],
            kdf: Some(Kdf { salt: vec![7; 16], m_kib: 65536, t: 3, p: 4 }),
        };
        db.save_vault_record(&master).unwrap();
        for f in ["roalt.db", "roalt.db-wal"] {
            let bytes = std::fs::read(dir.join(f)).unwrap_or_default();
            assert!(!bytes.windows(old.len()).any(|w| w == old.as_slice()), "old wrap left in {f}");
        }
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn master_record(wrap: u8) -> VaultRecord {
        VaultRecord {
            mode: VaultMode::Master,
            wrapped_key: vec![wrap; 64],
            kdf: Some(Kdf { salt: vec![7; 16], m_kib: 65536, t: 3, p: 4 }),
        }
    }

    fn recovery_record(wrap: u8) -> RecoveryRecord {
        RecoveryRecord { wrapped_key: vec![wrap; 64], kdf: Kdf { salt: vec![8; 16], m_kib: 262144, t: 3, p: 4 } }
    }

    #[test]
    fn recovery_record_outlives_a_password_change_but_not_master_mode() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.recovery_record().unwrap(), None);
        db.save_vault_record(&master_record(1)).unwrap();

        db.save_recovery_record(&recovery_record(2)).unwrap();
        assert_eq!(db.recovery_record().unwrap(), Some(recovery_record(2)));
        db.save_recovery_record(&recovery_record(3)).unwrap();
        assert_eq!(db.recovery_record().unwrap(), Some(recovery_record(3)), "one code at a time");

        db.save_vault_record(&master_record(4)).unwrap();
        assert_eq!(db.recovery_record().unwrap(), Some(recovery_record(3)), "a password change keeps it");

        db.save_vault_and_recovery(&master_record(5), &recovery_record(6)).unwrap();
        assert_eq!(db.vault_record().unwrap(), Some(master_record(5)));
        assert_eq!(db.recovery_record().unwrap(), Some(recovery_record(6)));

        db.save_vault_record(&VaultRecord { mode: VaultMode::Dpapi, wrapped_key: vec![9; 64], kdf: None }).unwrap();
        assert_eq!(db.recovery_record().unwrap(), None, "leaving master mode deletes it");
    }

    #[test]
    fn saving_vault_and_recovery_is_all_or_nothing() {
        let db = Db::open_in_memory().unwrap();
        db.save_vault_record(&master_record(1)).unwrap();
        db.save_recovery_record(&recovery_record(2)).unwrap();
        db.conn().execute_batch("CREATE TRIGGER no_recovery BEFORE INSERT ON vault_recovery BEGIN SELECT RAISE(ABORT, 'no'); END;").unwrap();
        assert!(db.save_vault_and_recovery(&master_record(3), &recovery_record(4)).is_err());
        assert_eq!(db.vault_record().unwrap(), Some(master_record(1)), "the old password still opens it");
        assert_eq!(db.recovery_record().unwrap(), Some(recovery_record(2)), "and the old code");
    }

    #[test]
    fn migration_keeps_an_existing_vault() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_version(&mut conn, 8).unwrap();
        conn.execute(
            "INSERT INTO vault (id, mode, wrapped_key, kdf_salt, kdf_m_kib, kdf_t, kdf_p) VALUES (1, 'master', ?1, ?2, 65536, 3, 4)",
            params![vec![1u8; 64], vec![7u8; 16]],
        )
        .unwrap();
        let db = Db::init(conn, None).unwrap();
        assert_eq!(db.vault_record().unwrap(), Some(master_record(1)));
        assert_eq!(db.recovery_record().unwrap(), None);
    }

    #[test]
    fn a_behind_database_is_snapshotted_before_migrating() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("roalt.db");
        let mut plain = Connection::open(&path).unwrap();
        migrations().to_version(&mut plain, 8).unwrap();
        plain
            .execute(
                "INSERT INTO accounts (user_id, username, display_name, sort_order, cookie, status, created_at, updated_at) VALUES (42, 'n', 'n', 0, x'00', 'valid', 0, 0)",
                [],
            )
            .unwrap();
        drop(plain);
        drop(Db::open(&path).unwrap());
        let snaps = snapshot_dir(&path);
        let names = || {
            let mut n: Vec<String> = std::fs::read_dir(&snaps).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            n.sort();
            n
        };
        let found = names();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("roalt-v8-") && found[0].ends_with(".db") && found[1] == format!("{}.key", found[0]));
        let snap = snaps.join(&found[0]);
        let c = Connection::open(&snap).unwrap();
        cipher::unlock(&c, &cipher::read_key(&snap).unwrap()).unwrap();
        assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(), 8);
        assert_eq!(c.query_row("SELECT user_id FROM accounts", [], |r| r.get::<_, i64>(0)).unwrap(), 42);
        drop(c);
        drop(Db::open(&path).unwrap());
        assert_eq!(names(), found);
        drop_snapshots(&path);
        assert!(!snaps.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stale_snapshots_keeps_newest_three() {
        let names: Vec<String> = ["roalt-v23-20261201-090000.db", "roalt-v23-20261201-090000.db.key", "roalt-v9-20261203-120000.db", "roalt-v22-20261130-235959.db", "roalt-v8-20261202-000000.db", "notes.txt", "roalt-v23-20261204-080000.db.partial"]
            .map(String::from)
            .to_vec();
        assert_eq!(stale_snapshots(&names, 3), ["roalt-v22-20261130-235959.db"]);
        assert!(stale_snapshots(&names[..3], 3).is_empty());
    }

    #[test]
    fn pruning_never_takes_the_qa_snapshots() {
        let names: Vec<String> = ["roalt-preqa-v20-20200101-000000.db", "roalt-qa-left-20200101-000000.db", "roalt-v1-20261201-090000.db", "roalt-v2-20261202-090000.db", "roalt-v3-20261203-090000.db"]
            .map(String::from)
            .to_vec();
        assert_eq!(stale_snapshots(&names, 1), ["roalt-v1-20261201-090000.db", "roalt-v2-20261202-090000.db"]);
    }

    #[test]
    fn key_rotation_writes_the_values_it_is_given() {
        let db = Db::open_in_memory().unwrap();
        db.set_setting_value("kept", Some("old")).unwrap();
        db.commit_key_rotation(&master_record(2), &[], &[], &[("discord_webhook", Some("aa".into())), ("kept", None)]).unwrap();
        assert_eq!(db.setting_value("discord_webhook").unwrap().as_deref(), Some("aa"));
        assert_eq!(db.setting_value("kept").unwrap().as_deref(), Some("old"));
        assert_eq!(db.vault_record().unwrap(), Some(master_record(2)));
    }

    #[test]
    fn replaced_recovery_wrap_leaves_no_trace_on_disk() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("roalt.db");
        let db = Db::open(&path).unwrap();
        db.save_vault_record(&master_record(1)).unwrap();
        let old = b"OLD-RECOVERY-WRAP-MARKER-0123456".to_vec();
        db.save_recovery_record(&RecoveryRecord { wrapped_key: old.clone(), ..recovery_record(2) }).unwrap();
        add(&db, 1);
        db.save_recovery_record(&recovery_record(3)).unwrap();
        for f in ["roalt.db", "roalt.db-wal"] {
            let bytes = std::fs::read(dir.join(f)).unwrap_or_default();
            assert!(!bytes.windows(old.len()).any(|w| w == old.as_slice()), "old wrap left in {f}");
        }
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_main_account_listed_first() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        let main = |v| AccountPatch { main: Some(v), ..Default::default() };
        let mains = |db: &Db| db.accounts().unwrap().iter().filter(|x| x.main).map(|x| x.id).collect::<Vec<_>>();
        db.update_account(a, &main(true)).unwrap();
        db.update_account(b, &main(true)).unwrap();
        assert_eq!(mains(&db), [b]);
        assert_eq!(db.accounts().unwrap()[0].id, b, "the MAIN is listed first");
        db.update_account(b, &main(false)).unwrap();
        assert!(mains(&db).is_empty());
    }

    #[test]
    fn set_cookie_keeps_the_rest_of_the_row() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        let g = group(&db, "Alts");
        let p = AccountPatch { alias: Some("farm".into()), group_ids: Some(vec![g]), main: Some(true), ..Default::default() };
        db.update_account(id, &p).unwrap();
        let before = db.account(id).unwrap();
        db.set_cookie(id, b"fresh").unwrap();
        let a = db.account(id).unwrap();
        assert_eq!(db.account_cookie(id).unwrap(), (1, b"fresh".to_vec()));
        assert_eq!((a.alias.as_str(), a.group_ids.clone(), a.main), ("farm", vec![g], true));
        assert_eq!(a.profile, before.profile);
    }

    #[test]
    fn upsert_updates_and_keeps_user_details() {
        let db = Db::open_in_memory().unwrap();
        let other = add(&db, 1);
        let id = add(&db, 2);
        let (g1, g2) = (group(&db, "Alts"), group(&db, "Main"));
        let p = AccountPatch {
            alias: Some(" farm ".into()),
            notes: Some("n".into()),
            favourite: Some(true),
            group_ids: Some(vec![g2, g1]),
            allow_disconnect: Some(true),
            rejoin_same_server: Some(true),
            launch_args: Some(" --fast ".into()),
            discord_muted: Some(true),
            fps_cap: None,
            full_quality: None,
            main: None,
            custom_flags: None,
            clear_client_limits: None,
            profile: None,
        };

        db.update_account(id, &p).unwrap();
        db.reorder_accounts(&[id, other]).unwrap();
        let prefs = crate::model::ClientPrefs { limits: crate::model::Limits { cpu_cap: Some(25), eco: true, ..Default::default() }, anti_afk: false };
        db.set_client_limits(id, Some(&prefs)).unwrap();
        assert_eq!(db.account(other).unwrap().client_limits, None);
        db.set_client_limits(other, Some(&Default::default())).unwrap();
        assert_eq!(db.account(other).unwrap().client_limits, Some(Default::default()));
        db.set_client_limits(other, None).unwrap();
        assert_eq!(db.account(other).unwrap().client_limits, None);

        let new = NewAccount {
            user_id: 2,
            username: "renamed",
            display_name: "Shown",
            cookie: b"new",
            status: AccountStatus::Valid,
            checked_at: Some(5),
        };
        assert_eq!(db.upsert_account(&new).unwrap(), id);
        let a = db.account(id).unwrap();
        assert_eq!((a.username.as_str(), a.display_name.as_str()), ("renamed", "Shown"));
        assert_eq!((a.status, a.status_checked_at), (AccountStatus::Valid, Some(5)));
        assert_eq!((a.alias.as_str(), a.notes.as_str()), ("farm", "n"));
        assert!(a.favourite && a.allow_disconnect && a.discord_muted && a.rejoin_same_server);
        assert_eq!(a.launch_args.as_deref(), Some("--fast"));
        assert_eq!(a.group_ids, vec![g1, g2]);
        assert_eq!(a.sort_order, 0);
        assert_eq!(db.account_cookie(id).unwrap(), (2, b"new".to_vec()));
        assert_eq!(db.account_id_for_user(2).unwrap(), Some(id));
        assert_eq!(db.account_id_for_user(99).unwrap(), None);
        assert_eq!(db.accounts().unwrap().len(), 2);
        assert_eq!(a.client_limits, Some(prefs));
        db.update_account(id, &AccountPatch { clear_client_limits: Some(true), ..Default::default() }).unwrap();
        assert_eq!(db.account(id).unwrap().client_limits, None);
    }

    #[test]
    fn new_accounts_go_last() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        db.reorder_accounts(&[b, a]).unwrap();
        let c = add(&db, 3);
        assert_eq!(order(&db), vec![b, a, c]);
        assert_eq!(db.account(c).unwrap().sort_order, 2);
    }

    #[test]
    fn reorder_with_partial_list() {
        let db = Db::open_in_memory().unwrap();
        let ids: Vec<i64> = (1..=4).map(|u| add(&db, u)).collect();
        db.reorder_accounts(&[ids[2], 999, ids[0], ids[2]]).unwrap();
        assert_eq!(order(&db), vec![ids[2], ids[0], ids[1], ids[3]]);
        let sorts: Vec<i64> = db.accounts().unwrap().iter().map(|a| a.sort_order).collect();
        assert_eq!(sorts, vec![0, 1, 2, 3]);
    }

    #[test]
    fn prune_keeps_what_is_still_read() {
        let db = Db::open_in_memory().unwrap();
        let own = db.account(add(&db, 1)).unwrap().user_id;
        const DAY: i64 = 24 * 3_600_000;
        let now = 100 * DAY;
        let rows = [
            ("player:5", now - 2 * DAY, false),
            ("player:6", now - DAY / 2, true),
            ("gamestats:7", now - 2 * DAY, false),
            ("search:blox", now - 2 * DAY, false),
            ("search:bee", now - DAY / 2, true),
            ("game:8", 0, true),
            ("rolimons", 0, true),
            ("value:999", now - 31 * DAY, false),
            ("value:998", now - 2 * DAY, true),
        ];
        for (k, at, _) in rows {
            db.cache_put(k, "{}", at).unwrap();
        }
        db.cache_put(&format!("value:{own}"), "{}", 0).unwrap();
        db.cache_put(&format!("info:{own}"), "{}", 0).unwrap();
        assert_eq!(db.prune_cache(now).unwrap(), 4);
        for (k, _, kept) in rows {
            assert_eq!(db.cache_get(k, i64::MAX / 2, now).unwrap().is_some(), kept, "{k}");
        }
        assert!(db.cache_get(&format!("value:{own}"), i64::MAX / 2, now).unwrap().is_some(), "an account's own count");
        assert!(db.cache_get(&format!("info:{own}"), i64::MAX / 2, now).unwrap().is_some());
    }

    #[test]
    fn migration_moves_the_background_to_raw_bytes() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrations().to_version(&mut conn, 25).unwrap();
        conn.execute("INSERT INTO settings (key, value) VALUES ('background', '89504e47ff')", []).unwrap();
        let db = Db::init(conn, None).unwrap();
        assert_eq!(db.blob("background").unwrap(), Some(vec![0x89, b'P', b'N', b'G', 0xff]));
        assert_eq!(db.setting_value("background").unwrap(), None);
        db.set_blob("background", None).unwrap();
        assert_eq!(db.blob("background").unwrap(), None);
    }

    #[test]
    fn accounts_cached_reads_each_accounts_row() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        db.cache_put("value:1", "one", 5).unwrap();
        db.cache_put("value:3", "stranger", 5).unwrap();
        assert_eq!(db.accounts_cached("value:", None).unwrap(), vec![(a, 1, Some(("one".to_owned(), 5))), (b, 2, None)]);
        assert_eq!(db.accounts_cached("value:", Some([b].as_slice())).unwrap(), vec![(b, 2, None)]);
        assert_eq!(db.account_count().unwrap(), 2);
        assert_eq!(db.account_ids().unwrap(), db.accounts().unwrap().iter().map(|x| x.id).collect::<Vec<_>>());
    }

    #[test]
    fn remove_cascades_groups() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        let g = group(&db, "G");
        db.set_account_groups(a, &[g]).unwrap();
        db.set_account_groups(b, &[g]).unwrap();
        let (ua, ub) = (db.account(a).unwrap().user_id, db.account(b).unwrap().user_id);
        for k in [format!("info:{ua}"), format!("headshot:{ua}"), format!("value:{ua}"), format!("info:{ub}")] {
            db.cache_put(&k, "{}", 1).unwrap();
        }
        db.remove_accounts(&[a, 404]).unwrap();
        for k in [format!("info:{ua}"), format!("headshot:{ua}"), format!("value:{ua}")] {
            assert_eq!(db.cache_get(&k, i64::MAX / 2, 1).unwrap(), None, "{k}");
        }
        assert!(db.cache_get(&format!("info:{ub}"), i64::MAX / 2, 1).unwrap().is_some());
        assert_eq!(order(&db), vec![b]);
        let links: i64 = db.conn().query_row("SELECT COUNT(*) FROM account_groups", [], |r| r.get(0)).unwrap();
        assert_eq!(links, 1);
        db.remove_group(g).unwrap();
        assert!(db.account(b).unwrap().group_ids.is_empty());
        assert!(matches!(db.account(a), Err(AppError::NotFound)));
    }

    #[test]
    fn update_account_validates() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        assert!(is_invalid(db.update_account(id, &patch(|p| p.alias = Some("x".repeat(65))))));
        assert!(is_invalid(db.update_account(id, &patch(|p| p.notes = Some("x".repeat(2001))))));
        assert!(is_invalid(db.update_account(id, &patch(|p| p.group_ids = Some(vec![77])))));
        assert!(matches!(db.update_account(404, &AccountPatch::default()), Err(AppError::NotFound)));

        let mixed = AccountPatch { alias: Some("kept?".into()), group_ids: Some(vec![77]), ..Default::default() };
        assert!(is_invalid(db.update_account(id, &mixed)));
        assert_eq!(db.account(id).unwrap().alias, "");

        db.update_account(id, &patch(|p| p.alias = Some("é".repeat(64)))).unwrap();
        assert_eq!(db.account(id).unwrap().alias.chars().count(), 64);
    }

    #[test]
    fn groups_unique_and_rename() {
        let db = Db::open_in_memory().unwrap();
        let input = |id: Option<i64>, name: &str, color: Option<&str>| GroupInput {
            id,
            name: name.into(),
            color: color.map(Into::into),
            defaults: None,
        };
        let g = db.save_group(&input(None, "  PvP ", Some("#ABCDEF"))).unwrap();
        assert_eq!((g.name.as_str(), g.color.as_deref(), g.sort_order), ("PvP", Some("#abcdef"), 0));
        assert!(is_invalid(db.save_group(&input(None, "pvp", None))));
        assert!(is_invalid(db.save_group(&input(None, "   ", None))));
        assert!(is_invalid(db.save_group(&input(None, &"x".repeat(41), None))));
        assert!(is_invalid(db.save_group(&input(None, "x", Some("#fff")))));

        let other = group(&db, "Farm");
        let renamed = db.save_group(&input(Some(g.id), "PVP", None)).unwrap();
        assert_eq!((renamed.id, renamed.name.as_str(), renamed.color), (g.id, "PVP", None));
        assert!(is_invalid(db.save_group(&input(Some(other), "pvp", None))));
        assert!(matches!(db.save_group(&input(Some(404), "New", None)), Err(AppError::NotFound)));
        let names: Vec<String> = db.groups().unwrap().into_iter().map(|g| g.name).collect();
        assert_eq!(names, vec!["PVP", "Farm"]);
    }

    #[test]
    fn group_by_name_or_create_is_idempotent() {
        let db = Db::open_in_memory().unwrap();
        let a = db.group_by_name_or_create("Alts", Some("#123456")).unwrap();
        assert_eq!(db.group_by_name_or_create(" alts ", None).unwrap(), a);
        assert_eq!(db.groups().unwrap().len(), 1);
        assert_ne!(db.group_by_name_or_create("Mains", None).unwrap(), a);
    }

    #[test]
    fn stored_settings_with_park_minimized_still_load() {
        let db = Db::open_in_memory().unwrap();
        db.save_settings(&Settings { auto_lock_minutes: 3, ..Settings::default() }).unwrap();
        db.conn().execute("UPDATE settings SET value = json_set(value, '$.parkMinimized', 1) WHERE key = 'settings'", []).unwrap();
        let raw: String = db.conn().query_row("SELECT value FROM settings WHERE key = 'settings'", [], |r| r.get(0)).unwrap();
        assert!(raw.contains("parkMinimized"));
        assert_eq!(db.settings().unwrap().auto_lock_minutes, 3);
    }

    #[test]
    fn settings_default_and_round_trip() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(db.settings().unwrap(), Settings::default());
        let discord = crate::model::DiscordEvents { report_at: "07:00".into(), ..Default::default() };
        let s = Settings { auto_lock_minutes: 3, clipboard_clear_seconds: 9, discord, ..Settings::default() };
        db.save_settings(&s).unwrap();
        db.save_settings(&s).unwrap();
        assert_eq!(db.settings().unwrap(), s);
        db.conn().execute("UPDATE settings SET value = 'nope' WHERE key = 'settings'", []).unwrap();
        assert_eq!(db.settings().unwrap(), Settings::default());
        let old = r#"{"autoLockMinutes":3,"remote":{"enabled":true}}"#;
        db.conn().execute("UPDATE settings SET value = ?1 WHERE key = 'settings'", [old]).unwrap();
        assert_eq!(db.settings().unwrap().auto_lock_minutes, 3);

        let on = Settings { allow_public_networks: false, ..Settings::default() };
        let db2 = Db::open_in_memory().unwrap();
        db2.set_setting_value(PUBLIC_GUARD_OFF_ONCE, None).unwrap();
        db2.save_settings(&on).unwrap();
        db2.public_guard_off_once().unwrap();
        assert!(db2.settings().unwrap().allow_public_networks, "off once");
        db2.save_settings(&on).unwrap();
        db2.public_guard_off_once().unwrap();
        assert!(!db2.settings().unwrap().allow_public_networks, "the user's later choice stays");
        assert!(Settings::default().allow_public_networks);

        let heavy = Settings { background_dim: 90, ..Settings::default() };
        db2.set_setting_value(BACKGROUND_COVER_ONCE, None).unwrap();
        db2.save_settings(&heavy).unwrap();
        db2.background_cover_once().unwrap();
        assert_eq!(db2.settings().unwrap().background_dim, Settings::default().background_dim);
        db2.save_settings(&heavy).unwrap();
        db2.background_cover_once().unwrap();
        assert_eq!(db2.settings().unwrap().background_dim, 90, "the user's later choice stays");

        for (main_first, mode) in [(true, crate::model::TunerMode::Auto), (false, crate::model::TunerMode::Watch)] {
            let db3 = Db::open_in_memory().unwrap();
            db3.set_setting_value(TUNER_FROM_MAIN_FIRST_ONCE, None).unwrap();
            db3.set_setting_value("settings", Some(&format!(r#"{{"mainFirst":{main_first},"fairCap":true}}"#))).unwrap();
            db3.tuner_from_main_first_once().unwrap();
            assert_eq!((db3.settings().unwrap().tuner.mode, db3.settings().unwrap().fair_cap), (mode, true));
            db3.save_settings(&Settings { tuner: crate::model::TunerSettings { mode: crate::model::TunerMode::Off, ..Default::default() }, ..Settings::default() }).unwrap();
            db3.tuner_from_main_first_once().unwrap();
            assert_eq!(db3.settings().unwrap().tuner.mode, crate::model::TunerMode::Off, "the user's later choice stays");
        }
        assert_eq!(Settings::default().tuner.mode, crate::model::TunerMode::Watch);

        for has_account in [true, false] {
            let db4 = Db::open_in_memory().unwrap();
            assert!(!db4.settings().unwrap().advanced_mode, "a new install starts simple");
            db4.save_settings(&Settings { fps_cap: 45, ..Settings::default() }).unwrap();
            if has_account {
                add(&db4, 7);
            }
            db4.advanced_for_existing_once().unwrap();
            assert!(!db4.settings().unwrap().advanced_mode, "accounts added after the first start change nothing");
            db4.set_setting_value(ADVANCED_FOR_EXISTING_ONCE, None).unwrap();
            db4.advanced_for_existing_once().unwrap();
            let v = db4.settings().unwrap();
            assert_eq!((v.advanced_mode, v.fps_cap), (has_account, 45));
            db4.save_settings(&Settings { advanced_mode: false, ..v }).unwrap();
            db4.advanced_for_existing_once().unwrap();
            assert!(!db4.settings().unwrap().advanced_mode, "the user's later choice stays");
        }

        assert_eq!(db.setting_value("discord_webhook").unwrap(), None);
        db.set_setting_value("discord_webhook", Some("00ff")).unwrap();
        db.save_settings(&s).unwrap();
        assert_eq!((db.setting_value("discord_webhook").unwrap().as_deref(), db.settings().unwrap()), (Some("00ff"), s));
        db.set_setting_value("discord_webhook", None).unwrap();
        assert_eq!(db.setting_value("discord_webhook").unwrap(), None);
    }

    #[test]
    fn server_history_keeps_the_newest_per_account() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        let visit = |job: &str, at| ServerVisit { place_id: 7, job_id: job.into(), private: false, joined_at: at };
        db.add_server(id, &visit("a", 1)).unwrap();
        db.add_server(id, &visit("a", 2)).unwrap();
        assert_eq!(db.servers(id).unwrap().len(), 1, "the same server again isn't a new visit");
        assert_eq!(db.servers_since(7, 1).unwrap(), ["a"]);
        assert!(db.servers_since(7, 2).unwrap().is_empty() && db.servers_since(8, 0).unwrap().is_empty(), "older, or another game's");
        for i in 0..MAX_SERVERS + 5 {
            db.add_server(id, &visit(&format!("job{i}"), i)).unwrap();
        }
        let all = db.servers(id).unwrap();
        assert_eq!(all.len() as i64, MAX_SERVERS);
        assert_eq!(all[0].job_id, format!("job{}", MAX_SERVERS + 4), "newest first");
    }

    #[test]
    fn recent_servers_lists_each_server_once_with_its_accounts() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        let visit = |job: &str, private, at| ServerVisit { place_id: 7, job_id: job.into(), private, joined_at: at };
        db.add_server(a, &visit("old", false, 1)).unwrap();
        db.add_server(a, &visit("shared", false, 2)).unwrap();
        db.add_server(b, &visit("shared", false, 5)).unwrap();
        db.add_server(b, &visit("vip", true, 3)).unwrap();
        let got = db.recent_servers().unwrap();
        assert_eq!(got.iter().map(|s| s.job_id.as_str()).collect::<Vec<_>>(), ["shared", "vip", "old"], "newest visit first");
        let mut ids = got[0].account_ids.clone();
        ids.sort_unstable();
        assert_eq!((ids, got[0].joined_at, got[1].private), (vec![a, b], 5, true));
    }

    #[test]
    fn full_quality_is_kept() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        assert!(!db.account(id).unwrap().full_quality);
        db.update_account(id, &patch(|p| p.full_quality = Some(true))).unwrap();
        assert!(db.account(id).unwrap().full_quality);
        assert_eq!(db.full_quality_accounts().unwrap(), [id]);
    }

    #[test]
    fn group_defaults_fill_what_an_account_leaves_unset() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        let group = |name: &str, d: GroupDefaults| db.save_group(&GroupInput { id: None, name: name.into(), color: None, defaults: Some(d) }).unwrap();
        let prefs = crate::model::ClientPrefs { anti_afk: false, ..Default::default() };
        let first = group("first", GroupDefaults { fps_cap: Some(30), full_quality: Some(false), client: Some(prefs), ..Default::default() });
        let second = group(
            "second",
            GroupDefaults { fps_cap: Some(60), full_quality: Some(true), launch_args: Some("  -x ".into()), allow_disconnect: Some(true), rejoin_same_server: Some(true), ..Default::default() },
        );
        assert_eq!(second.defaults.launch_args.as_deref(), Some("-x"), "trimmed");
        db.set_account_groups(a, &[second.id, first.id]).unwrap();

        let e = db.effective(a).unwrap();
        assert_eq!((e.fps_cap, e.full_quality, e.launch_args.as_deref(), e.allow_disconnect, e.discord_muted), (Some(30), false, Some("-x"), true, false));
        assert_eq!(e.client_limits, Some(prefs));
        assert!(e.rejoin_same_server && !db.account(a).unwrap().rejoin_same_server);
        assert!(db.full_quality_accounts().unwrap().is_empty(), "the first group says no");
        assert_eq!(db.account(a).unwrap().fps_cap, None);
        assert_eq!(db.effective(b).unwrap(), db.account(b).unwrap());

        let on = crate::model::ClientPrefs::default();
        db.remember_client_prefs(a, on).unwrap();
        assert_eq!(db.effective(a).unwrap().client_limits, Some(on), "the account's own choice beats the group's");
        db.remember_client_prefs(a, prefs).unwrap();
        assert_eq!(db.account(a).unwrap().client_limits, None, "what the group gives anyway isn't stored");
        db.remember_client_prefs(b, on).unwrap();
        assert_eq!(db.account(b).unwrap().client_limits, None, "nor is the default");

        db.update_account(a, &patch(|p| p.fps_cap = Some(15))).unwrap();
        db.update_account(a, &patch(|p| p.full_quality = Some(true))).unwrap();
        let e = db.effective(a).unwrap();
        assert_eq!((e.fps_cap, e.full_quality), (Some(15), true));
        assert_eq!(db.full_quality_accounts().unwrap(), [a]);

        db.update_account(a, &patch(|p| p.full_quality = Some(false))).unwrap();
        db.set_account_groups(a, &[second.id]).unwrap();
        db.set_account_groups(b, &[second.id]).unwrap();
        assert_eq!(db.full_quality_accounts().unwrap(), [a, b]);
        db.set_group_defaults(second.id, &GroupDefaults { fps_cap: Some(0), launch_args: Some(" ".into()), client: Some(Default::default()), ..Default::default() }).unwrap();
        assert_eq!(db.groups().unwrap().iter().find(|g| g.id == second.id).unwrap().defaults, GroupDefaults::default());
        assert!(db.full_quality_accounts().unwrap().is_empty());

        let fav = db.save_favourite(None, "f", b"target", &[], false).unwrap();
        db.set_favourite_options(fav, &crate::model::FavouriteOptions { group_ids: vec![first.id, second.id], ..Default::default() }).unwrap();
        db.remove_group(second.id).unwrap();
        assert_eq!(db.favourites().unwrap()[0].options.group_ids, [first.id]);
        db.remove_group(first.id).unwrap();
        assert!(db.favourites().unwrap()[0].options.group_ids.is_empty());
    }
    #[test]
    fn playtime_adds_up_and_goes_with_its_account() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        db.add_playtime(&[(a, 7, 1_000), (b, 7, 500)], 10).unwrap();
        db.add_playtime(&[(a, 7, 2_000), (a, 9, 300), (9_999, 7, 1)], 20).unwrap();
        let rows = db.playtime().unwrap();
        let row = |acc, place| rows.iter().find(|r| r.account_id == acc && r.place_id == place).map(|r| (r.ms, r.last_played));
        assert_eq!(row(a, 7), Some((3_000, 20)), "added up, last played moves on");
        assert_eq!((row(b, 7), row(a, 9)), (Some((500, 10)), Some((300, 20))));
        assert_eq!(rows.len(), 3, "a removed account's time is skipped");
        assert_eq!(rows[0].ms, 3_000, "most played first");
        db.remove_accounts(&[a]).unwrap();
        assert!(db.playtime().unwrap().iter().all(|r| r.account_id == b), "goes with its account");
    }

    #[test]
    fn playtime_is_also_kept_by_day_for_90_days() {
        let db = Db::open_in_memory().unwrap();
        let a = add(&db, 1);
        const DAY: i64 = 86_400_000;
        let then = 1_700_000_000_000 / DAY * DAY + DAY / 2;
        db.add_playtime(&[(a, 7, 1_000), (a, 9, 500), (9_999, 7, 1)], then).unwrap();
        let days = db.playtime_days().unwrap();
        assert_eq!((days.len(), days[0].account_id, days[0].ms), (1, a, 1_500), "both places on one day, no row for a removed account");
        assert!((20_231_114..=20_231_115).contains(&days[0].day), "{}", days[0].day);
        db.add_playtime(&[(a, 7, 200)], then + 89 * DAY).unwrap();
        assert_eq!(db.playtime_days().unwrap().len(), 2, "89 days back is kept");
        db.add_playtime(&[(a, 7, 300)], then + 100 * DAY).unwrap();
        let days = db.playtime_days().unwrap();
        assert_eq!(days.iter().map(|d| d.ms).collect::<Vec<_>>(), [200, 300], "older than 90 days is dropped, oldest first");
        db.add_playtime(&[(a, 7, 89_000)], then + 100 * DAY).unwrap();
        let cells = db.playtime_day_cells().unwrap();
        assert_eq!(cells[1][1..], ["user1", "1"].map(String::from), "89.3 s is a minute");
        assert!(cells[1][0].starts_with("2024-02-2"), "{}", cells[1][0]);
    }

    #[test]
    fn an_accounts_profile_is_kept_and_an_empty_one_removes_it() {
        let db = Db::open_in_memory().unwrap();
        let (id, other) = (add(&db, 1), add(&db, 2));
        let p = crate::performance::Profile { fps_cap: Some(10), tiny_on_launch: Some(true), ..Default::default() };
        db.update_account(id, &AccountPatch { profile: Some(p.clone()), ..Default::default() }).unwrap();
        assert_eq!(db.account(id).unwrap().profile, Some(p.clone()));
        assert_eq!(db.account(other).unwrap().profile, None);
        assert_eq!(db.account_profiles().unwrap(), [(id, p)].into());
        db.update_account(id, &AccountPatch { profile: Some(Default::default()), ..Default::default() }).unwrap();
        assert_eq!(db.account(id).unwrap().profile, None);
        assert!(db.account_profiles().unwrap().is_empty());
    }

    #[test]
    fn game_rules_are_kept_replaced_and_removed() {
        let db = Db::open_in_memory().unwrap();
        let p = crate::performance::Profile { fps_cap: Some(10), ..Default::default() };
        db.set_game_rule(7, "Farm", &p).unwrap();
        db.set_game_rule(8, "Other", &Default::default()).unwrap();
        assert_eq!(db.game_rules().unwrap()[&7], crate::model::GameRule { universe_id: 7, name: "Farm".into(), profile: p });
        let q = crate::performance::Profile { tiny_on_launch: Some(true), ..Default::default() };
        db.set_game_rule(7, "Farm 2", &q).unwrap();
        assert_eq!((db.game_rules().unwrap()[&7].name.as_str(), &db.game_rules().unwrap()[&7].profile), ("Farm 2", &q));
        db.conn().execute("UPDATE game_rules SET profile = 'nope' WHERE universe_id = 8", []).unwrap();
        assert_eq!(db.game_rules().unwrap().keys().collect::<Vec<_>>(), [&7], "an unreadable profile counts as none");
        db.remove_game_rule(7).unwrap();
        assert!(!db.game_rules().unwrap().contains_key(&7));
    }

    #[test]
    fn custom_flags_are_kept() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        assert!(db.account(id).unwrap().custom_flags.is_empty());
        let flags: std::collections::BTreeMap<String, String> = [("FIntDebugForceMSAASamples".into(), "2".into())].into();
        db.update_account(id, &AccountPatch { custom_flags: Some(flags.clone()), ..Default::default() }).unwrap();
        assert_eq!(db.account(id).unwrap().custom_flags, flags);
        db.update_account(id, &patch(|p| p.custom_flags = Some(Default::default()))).unwrap();
        assert!(db.account(id).unwrap().custom_flags.is_empty());
    }

    #[test]
    fn events_are_pruned_after_14_days_and_go_with_their_account() {
        let db = Db::open_in_memory().unwrap();
        let (a, b) = (add(&db, 1), add(&db, 2));
        let now = now_ms();
        let ev = |at, account_id, kind| NewEvent { at, account_id, instance_id: Some("i"), kind, detail: Some("why") };
        db.add_event(&ev(now - 15 * 24 * 3_600_000, Some(a), ActivityKind::Crash)).unwrap();
        db.add_event(&ev(now - 3_600_000, Some(a), ActivityKind::Drop)).unwrap();
        db.add_event(&ev(now - 60_000, None, ActivityKind::BatchDone)).unwrap();
        db.add_event(&ev(now, Some(b), ActivityKind::Launch)).unwrap();
        let kinds = |since| db.events(since).unwrap().into_iter().map(|e| e.kind).collect::<Vec<_>>();
        assert_eq!(kinds(0), [ActivityKind::Launch, ActivityKind::BatchDone, ActivityKind::Drop]);
        assert_eq!(kinds(now - 120_000), [ActivityKind::Launch, ActivityKind::BatchDone]);
        db.remove_accounts(&[a]).unwrap();
        assert_eq!(kinds(0), [ActivityKind::Launch, ActivityKind::BatchDone]);
        let cells = db.event_cells().unwrap();
        assert_eq!(cells[1][1..], ["", "batch_done", "i", "why"].map(String::from));
        assert_eq!(cells[0][1], "user2");
    }

    #[test]
    fn security_events_keep_newest_500_and_outlive_their_account() {
        let db = Db::open_in_memory().unwrap();
        let a = add(&db, 1);
        db.add_security_event(SecurityEventKind::CookieRevealed, Some(a), None, 1).unwrap();
        for i in 0..500 {
            db.add_security_event(SecurityEventKind::UnlockFailed, None, Some(&i.to_string()), i).unwrap();
        }
        db.add_event(&NewEvent { at: now_ms(), account_id: None, instance_id: None, kind: ActivityKind::Woke, detail: None }).unwrap();
        let all = db.security_events().unwrap();
        assert_eq!(all.len(), 500);
        assert_eq!((all[0].detail.as_deref(), all[499].detail.as_deref()), (Some("499"), Some("0")));
        assert_eq!(db.events(0).unwrap().len(), 1, "the activity stream is left alone");
        db.add_security_event(SecurityEventKind::DeviceApproved, Some(a), Some("Phone"), 2).unwrap();
        db.remove_accounts(&[a]).unwrap();
        let newest = &db.security_events().unwrap()[0];
        assert_eq!((newest.kind, newest.account_id, newest.detail.as_deref()), (SecurityEventKind::DeviceApproved, Some(a), Some("Phone")));
    }

    #[test]
    fn account_options_and_crashes() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        let a = db.account(id).unwrap();
        assert_eq!((a.allow_disconnect, a.launch_args), (false, None));
        db.update_account(id, &patch(|p| p.launch_args = Some("-x".into()))).unwrap();
        db.update_account(id, &patch(|p| p.launch_args = Some("  ".into()))).unwrap();
        assert_eq!(db.account(id).unwrap().launch_args, None);
        db.update_account(id, &patch(|p| p.fps_cap = Some(15))).unwrap();
        assert_eq!(db.account(id).unwrap().fps_cap, Some(15));
        db.update_account(id, &patch(|p| p.fps_cap = Some(0))).unwrap();
        assert_eq!(db.account(id).unwrap().fps_cap, None);


        let log = r"C:\logs\x.log";
        for n in 0..205 {
            db.add_crash(&NewCrash {
                instance_id: "i",
                account_id: id,
                kind: if n % 2 == 0 { CrashKind::Hang } else { CrashKind::Disconnect },
                at: n,
                uptime_ms: 5,
                reason: Some("Reason: 267"),
                place_id: None,
                log_path: (n == 204).then_some(log),
            })
            .unwrap();
        }
        let list = db.crashes().unwrap();
        assert_eq!(list.len(), 200);
        assert_eq!((list[0].at, list[0].kind, list[0].has_log), (204, CrashKind::Hang, true));
        assert_eq!((list[1].kind, list[1].has_log, list[199].at), (CrashKind::Disconnect, false, 5));
        assert_eq!(db.crash_log(list[0].id).unwrap(), log);
        assert_eq!(list[0].verdict, None);
        db.set_crash_verdict("i", "early").unwrap();
        db.set_crash_verdict("no such instance", "hang").unwrap();
        let list = db.crashes().unwrap();
        assert_eq!((list[0].verdict.as_deref(), list[1].verdict.as_deref()), (Some("early"), None));
        let cells = db.crash_cells().unwrap();
        assert_eq!(cells.len(), 200);
        assert_eq!(cells[0][1..], ["user1", "hang", "0", "", "Reason: 267", "early"].map(String::from), "when: {}", cells[0][0]);
        assert_eq!(cells[0][0].len(), 19, "a local date and time");
        assert!(matches!(db.crash_log(list[1].id), Err(AppError::NotFound)));
        db.remove_accounts(&[id]).unwrap();
        assert!(db.crashes().unwrap().is_empty());
    }

    #[test]
    fn tracked_clients_are_replaced_wholesale() {
        let db = Db::open_in_memory().unwrap();
        assert!(db.tracked().unwrap().is_empty());
        let row = |id: &str| (id.to_owned(), format!("{{\"id\":\"{id}\"}}"));
        db.save_tracked(&[row("a"), row("b")]).unwrap();
        let mut got = db.tracked().unwrap();
        got.sort();
        assert_eq!(got, [row("a").1, row("b").1]);
        db.save_tracked(&[row("b")]).unwrap();
        assert_eq!(db.tracked().unwrap(), [row("b").1]);
        db.save_tracked(&[]).unwrap();
        assert!(db.tracked().unwrap().is_empty());
    }

    #[test]
    fn favourites_crud_and_order() {
        let db = Db::open_in_memory().unwrap();
        let a = db.save_favourite(None, " Sky ", b"t1", &[1, 2], true).unwrap();
        let b = db.save_favourite(None, "VIP", b"t2", &[], false).unwrap();
        assert!(matches!(db.save_favourite(None, "  ", b"x", &[], true), Err(AppError::Invalid(_))));
        assert!(matches!(db.save_favourite(Some(999), "x", b"x", &[], true), Err(AppError::NotFound)));
        let list = db.favourites().unwrap();
        assert_eq!(list.iter().map(|f| (f.id, f.name.as_str())).collect::<Vec<_>>(), vec![(a, "Sky"), (b, "VIP")]);
        assert_eq!((list[0].account_ids.clone(), list[0].in_tray, list[0].target.clone()), (vec![1, 2], true, b"t1".to_vec()));
        db.save_favourite(Some(a), "Sky 2", b"t3", &[3], false).unwrap();
        let options = crate::model::FavouriteOptions { same_server: Some(crate::model::SameServer::RandomPublic), fps_cap: Some(30), group_ids: vec![4], hotkey: "Ctrl+Alt+1".into(), profile: Some(crate::performance::Profile { fps_cap: Some(20), low_graphics: Some(true), ..Default::default() }) };
        db.set_favourite_options(a, &options).unwrap();
        db.save_favourite(Some(a), "Sky 2", b"t3", &[3], false).unwrap();
        let rows = db.favourites().unwrap();
        assert_eq!(rows.iter().find(|f| f.id == a).unwrap().options, options);
        assert_eq!(rows.iter().find(|f| f.id == b).unwrap().options, Default::default());
        db.reorder_favourites(&[b]).unwrap();
        let list = db.favourites().unwrap();
        assert_eq!(list.iter().map(|f| f.id).collect::<Vec<_>>(), vec![b, a]);
        assert_eq!(list[1].name, "Sky 2");
        db.remove_favourite(b).unwrap();
        assert_eq!(db.favourites().unwrap().len(), 1);
    }

    #[test]
    fn vault_record_round_trip() {
        let db = Db::open_in_memory().unwrap();
        let dpapi = VaultRecord { mode: VaultMode::Dpapi, wrapped_key: vec![1, 2, 3], kdf: None };
        db.save_vault_record(&dpapi).unwrap();
        assert_eq!(db.vault_record().unwrap(), Some(dpapi));

        let master = VaultRecord {
            mode: VaultMode::Master,
            wrapped_key: vec![9; 40],
            kdf: Some(Kdf { salt: vec![7; 16], m_kib: 65536, t: 3, p: 4 }),
        };
        db.save_vault_record(&master).unwrap();
        assert_eq!(db.vault_record().unwrap(), Some(master));
        let rows: i64 = db.conn().query_row("SELECT COUNT(*) FROM vault", [], |r| r.get(0)).unwrap();
        assert_eq!(rows, 1);

        let back = VaultRecord { mode: VaultMode::Dpapi, wrapped_key: vec![4], kdf: None };
        db.save_vault_record(&back).unwrap();
        let salt: Option<Vec<u8>> = db.conn().query_row("SELECT kdf_salt FROM vault", [], |r| r.get(0)).unwrap();
        assert_eq!(salt, None);
        assert_eq!(db.vault_record().unwrap(), Some(back));
    }

    #[test]
    fn cookie_and_status() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 42);
        assert_eq!(db.account_cookie(id).unwrap(), (42, b"blob".to_vec()));
        db.set_cookie(id, b"rotated").unwrap();
        assert_eq!(db.account_cookie(id).unwrap().1, b"rotated".to_vec());

        db.set_status(id, AccountStatus::Invalid, 10, None, None).unwrap();
        let a = db.account(id).unwrap();
        assert_eq!((a.status, a.status_checked_at, a.username.as_str()), (AccountStatus::Invalid, Some(10), "user42"));
        db.set_status(id, AccountStatus::Valid, 11, Some("new"), Some("New")).unwrap();
        let a = db.account(id).unwrap();
        assert_eq!((a.status, a.username.as_str(), a.display_name.as_str()), (AccountStatus::Valid, "new", "New"));

        assert!(matches!(db.account_cookie(404), Err(AppError::NotFound)));
        assert!(matches!(db.set_cookie(404, b"x"), Err(AppError::NotFound)));
        assert!(matches!(db.set_status(404, AccountStatus::Valid, 1, None, None), Err(AppError::NotFound)));

        assert_eq!(db.account(id).unwrap().refreshed_at, None);
        db.set_refreshed(id, 12).unwrap();
        assert_eq!(db.account(id).unwrap().refreshed_at, Some(12));
        assert!(matches!(db.set_refreshed(404, 1), Err(AppError::NotFound)));

        assert_eq!((db.account(id).unwrap().standing, db.account(id).unwrap().standing_until), (Standing::Unknown, None));
        db.set_standing(id, Standing::Banned, Some(99)).unwrap();
        let a = db.account(id).unwrap();
        assert_eq!((a.standing, a.standing_until), (Standing::Banned, Some(99)));
        assert!(matches!(db.set_standing(404, Standing::Good, None), Err(AppError::NotFound)));
    }

    #[test]
    fn set_meta_and_groups_for_import() {
        let db = Db::open_in_memory().unwrap();
        let id = add(&db, 1);
        let meta = AccountMeta { alias: "a".into(), notes: "b".into(), favourite: true };
        db.set_meta(id, &meta).unwrap();
        let g = db.group_by_name_or_create("G", None).unwrap();
        db.set_account_groups(id, &[g, g]).unwrap();
        let a = db.account(id).unwrap();
        assert_eq!((a.alias.as_str(), a.notes.as_str(), a.favourite), ("a", "b", true));
        assert_eq!(a.group_ids, vec![g]);
        db.set_account_groups(id, &[]).unwrap();
        assert!(db.account(id).unwrap().group_ids.is_empty());
        assert!(matches!(db.set_meta(404, &meta), Err(AppError::NotFound)));
        assert!(matches!(db.set_account_groups(404, &[g]), Err(AppError::NotFound)));
    }

    #[test]
    fn wal_read_pool_and_settings_cache_handle_concurrent_readers_and_writers() {
        let dir = std::env::temp_dir().join(format!("roalt-e17-{}", uuid::Uuid::new_v4()));
        let path = dir.join("roalt.db");
        let db = Arc::new(Db::open(&path).unwrap());
        assert_eq!(db.readers.len(), 3);
        for i in 1..=50 {
            add(&db, i);
        }
        let mut threads = Vec::new();
        for _ in 0..8 {
            let db = db.clone();
            threads.push(std::thread::spawn(move || {
                for _ in 0..40 {
                    assert!(db.accounts().unwrap().len() >= 50);
                    let _ = db.settings().unwrap();
                    let _ = db.tracked().unwrap();
                }
            }));
        }
        let writer_db = db.clone();
        let writer = std::thread::spawn(move || {
            for i in 0..20 {
                let mut s = writer_db.settings().unwrap();
                s.launch_delay_ms = 2000 + i * 100;
                writer_db.save_settings(&s).unwrap();
                writer_db.save_tracked(&[("inst-1".into(), format!("{{\"n\":{i}}}"))]).unwrap();
            }
        });
        writer.join().unwrap();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(db.settings().unwrap().launch_delay_ms, 3900);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
