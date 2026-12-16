mod gate;
mod oauth;
mod restore;

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};

use crate::App;
use crate::commands::now_ms;
use crate::error::{AppError, Result};
use crate::self_update::hex_key;
use crate::model::{QaCode, QaStatus, QaUser};
use crate::storage::Db;

pub use gate::{Build, MAX_INSTALLER};
pub use oauth::is_callback;

pub const BUILD: bool = option_env!("ROALT_QA").is_some();
pub const QA_EVENT: &str = "app://qa";
pub const QA_FAILED_EVENT: &str = "app://qa-failed";
pub const QA_SWITCHING_EVENT: &str = "app://qa-switching";
const CLIENT_ID: &str = "4628233220575579002";
const GROUP_ID: i64 = 32843330;
const QA_ROLE_ID: i64 = 826666087;
const OWNER_ID: i64 = 4864506063;
const LEASE_PUBLIC_KEY: &str = "91b7d396e63f0224349a2d06a0ede1b4f993be593464fad05e6acb274a725c36efe9f8857a97746f4bf7f3ef9d23ed83465062b782b4e0fd509e3ab7c6ab8afd";
const SESSION_KEY: &str = "qaSession";
const LEASE_KEY: &str = "qaLease";
const INSTALL_KEY: &str = "qaInstall";
const VISIBLE_KEY: &str = "qaVisible";
const STABLE_SCHEMA_KEY: &str = "qaStableSchema";
const SEEN_KEY: &str = "qaSeen";
const SEEN_STEP_S: i64 = 5 * 60;
const VISIBLE_FOR_MS: i64 = 24 * 60 * 60 * 1000;
const RETRY_FAILED_MS: i64 = 60 * 60 * 1000;
const CLOCK_SLACK_S: i64 = 5 * 60;
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const RETRY_LOCKED: Duration = Duration::from_secs(60);
const WHILE_LOCKED: &[&str] = &[
    "qa_status", "qa_sign_in", "qa_code_start", "qa_code_finish", "qa_sign_out", "qa_back_to_stable", "vault_status", "settings_get", "settings_set", "platform_caps", "background_get", "online_ping",
    "remote_status", "app_quit", "window_to_tray", "splash_done", "extras", "app_activity",
];

static STARTED_LOCKED: OnceLock<bool> = OnceLock::new();
static CODE_TICKET: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
struct Session {
    token: String,
    user: QaUser,
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
struct Seen {
    until: i64,
    ids: Vec<i64>,
    visible: bool,
}

#[derive(Deserialize)]
struct Claims {
    v: u8,
    sub: String,
    name: String,
    install: String,
    iat: i64,
    exp: i64,
}

impl From<gate::Fail> for AppError {
    fn from(f: gate::Fail) -> Self {
        AppError::Invalid(match f {
            gate::Fail::Ended => tr!("Your QA sign-in ended. Sign in again."),
            gate::Fail::NotQa => tr!("This Roblox account isn't QA in RoALT Community."),
            gate::Fail::BadCode => tr!("Roblox didn't accept the sign-in. Try again."),
            gate::Fail::CodeMissing => tr!("RoALT can't see the code in your Roblox About text yet. Check that you saved it and that everyone can see your bio, then try again."),
            gate::Fail::CodeExpired => tr!("This code has run out. Close this and get a new one."),
            gate::Fail::Busy => tr!("Too many sign-in attempts. Try again in a few minutes."),
            gate::Fail::Gone => tr!("This QA build was withdrawn."),
            gate::Fail::Mismatch => tr!("The downloaded QA build didn't match what the QA server listed."),
            gate::Fail::Roblox => tr!("RoALT's QA server can't get an answer from Roblox. Try again later."),
            gate::Fail::Unreachable => tr!("RoALT can't connect to its QA server. Your network, VPN or antivirus may be blocking it. Try another network or a VPN."),
            gate::Fail::Down => tr!("RoALT's QA server had a problem. Try again later."),
        })
    }
}

fn read<T: for<'a> Deserialize<'a>>(db: &Db, key: &str) -> Option<T> {
    db.setting_value(key).ok().flatten().and_then(|v| serde_json::from_str(&v).ok())
}

fn json(v: &impl Serialize) -> String {
    serde_json::to_string(v).expect("plain structs serialize")
}

fn session(db: &Db) -> Option<Session> {
    read(db, SESSION_KEY)
}

fn machine() -> &'static str {
    static GUID: OnceLock<String> = OnceLock::new();
    GUID.get_or_init(|| {
        #[cfg(windows)]
        {
            crate::launcher::client::reg_string(windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Cryptography", Some("MachineGuid")).unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            String::new()
        }
    })
}

fn bound(random: &str, machine: &str) -> String {
    let hash = Sha256::digest(format!("{machine}:{random}"));
    uuid::Builder::from_random_bytes(hash[..16].try_into().expect("a SHA-256 has 16 bytes to spare")).into_uuid().to_string()
}

fn install(db: &Db) -> Result<String> {
    let random = match db.setting_value(INSTALL_KEY)? {
        Some(r) => r,
        None => {
            let r = uuid::Uuid::new_v4().to_string();
            db.set_setting_value(INSTALL_KEY, Some(&r))?;
            r
        }
    };
    Ok(bound(&random, machine()))
}

fn lease_user(lease: &str, key: &[u8; 64], install: &str, now_s: i64, seen_s: i64) -> Option<(QaUser, i64)> {
    let (body, sig) = lease.split_once('.')?;
    let sig = URL_SAFE_NO_PAD.decode(sig).ok()?;
    if !crate::self_update::verify(key, body.as_bytes(), &sig) {
        return None;
    }
    let c: Claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).ok()?).ok()?;
    (c.v == 1 && c.install == install && now_s >= c.iat.max(seen_s) - CLOCK_SLACK_S && now_s < c.exp).then_some((QaUser { id: c.sub, name: c.name }, c.exp))
}

fn lease(db: &Db) -> Option<(QaUser, i64)> {
    let lease = db.setting_value(LEASE_KEY).ok().flatten()?;
    let random = db.setting_value(INSTALL_KEY).ok().flatten()?;
    let (now, seen) = (now_ms() / 1000, read::<i64>(db, SEEN_KEY).unwrap_or(0));
    let held = lease_user(&lease, &hex_key(LEASE_PUBLIC_KEY), &bound(&random, machine()), now, seen)?;
    if now > seen + SEEN_STEP_S
        && let Err(e) = db.set_setting_value(SEEN_KEY, Some(&now.to_string()))
    {
        log::debug!("QA: lease check time not remembered: {e}");
    }
    Some(held)
}

fn account_ids(db: &Db) -> Vec<i64> {
    let mut ids: Vec<i64> = db.accounts().map(|a| a.into_iter().map(|a| a.user_id).collect()).unwrap_or_default();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn known_visible(db: &Db, ids: &[i64], now: i64) -> Option<bool> {
    if !cfg!(windows) {
        return Some(false);
    }
    if BUILD || session(db).is_some() || ids.contains(&OWNER_ID) {
        return Some(true);
    }
    read::<Seen>(db, VISIBLE_KEY).filter(|s| s.ids == ids && now < s.until).map(|s| s.visible)
}

async fn visible(s: &App) -> bool {
    let (ids, now) = (account_ids(&s.db), now_ms());
    if let Some(v) = known_visible(&s.db, &ids, now) {
        return v;
    }
    let mut failed = false;
    for &id in &ids {
        match s.api.group_role(id, GROUP_ID).await {
            Ok(Some(QA_ROLE_ID)) => return remember(&s.db, Seen { until: now + VISIBLE_FOR_MS, ids, visible: true }),
            Ok(_) => {}
            Err(e) => {
                log::info!("QA: group role of {id} not loaded: {e}");
                failed = true;
            }
        }
    }
    let until = now + if failed { RETRY_FAILED_MS } else { VISIBLE_FOR_MS };
    remember(&s.db, Seen { until, ids, visible: false })
}

fn remember(db: &Db, seen: Seen) -> bool {
    if let Err(e) = db.set_setting_value(VISIBLE_KEY, Some(&json(&seen))) {
        log::debug!("QA visibility isn't remembered: {e}");
    }
    seen.visible
}

pub fn locked(db: &Db) -> bool {
    BUILD && lease(db).is_none()
}

pub fn start(db: &Db) -> bool {
    if BUILD {
        remember_stable_schema(db);
    }
    *STARTED_LOCKED.get_or_init(|| locked(db))
}

fn remember_stable_schema(db: &Db) {
    let found = db.found_version();
    if found > 0
        && read::<i64>(db, STABLE_SCHEMA_KEY).is_none()
        && let Err(e) = db.set_setting_value(STABLE_SCHEMA_KEY, Some(&found.to_string()))
    {
        log::warn!("QA: the data version stable left isn't remembered: {e}");
    }
}

fn restart_if_changed(app: &AppHandle) {
    let now = locked(&app.state::<App>().db);
    if STARTED_LOCKED.get().is_some_and(|&was| was != now) {
        log::warn!("QA: this build is now {}, restarting so background work matches", if now { "locked" } else { "unlocked" });
        app.restart();
    }
}

pub fn refuses(db: &Db, command: &str) -> bool {
    BUILD && !WHILE_LOCKED.contains(&command) && locked(db)
}

pub fn guard(db: &Db) -> Result<()> {
    if locked(db) {
        return Err(AppError::Invalid(tr!("This QA build is locked. Sign in with Roblox, or go back to stable.")));
    }
    Ok(())
}

fn snapshots(data_dir: &Path) -> std::path::PathBuf {
    crate::storage::snapshot_dir(&data_dir.join(crate::DB_FILE))
}

fn local(s: &App, visible: bool) -> QaStatus {
    let lease = lease(&s.db);
    QaStatus {
        visible,
        build: BUILD,
        user: session(&s.db).map(|s| s.user),
        lease_until: lease.as_ref().map(|(_, exp)| exp * 1000),
        locked: BUILD && lease.is_none(),
        pre_qa: way_back(s, false).ok().flatten().is_some(),
    }
}

fn emit(app: &AppHandle) {
    let s = app.state::<App>();
    let visible = known_visible(&s.db, &account_ids(&s.db), now_ms()).unwrap_or(false);
    let _ = app.emit(QA_EVENT, local(&s, visible));
}

fn way_back(s: &App, start_fresh: bool) -> Result<Option<restore::Data>> {
    Ok(restore::plan(s.db.schema_version()?, restore::preqa(&snapshots(&s.data_dir)), read(&s.db, STABLE_SCHEMA_KEY), start_fresh))
}

fn forget(db: &Db) -> Result<()> {
    db.set_setting_value(SESSION_KEY, None)?;
    db.set_setting_value(LEASE_KEY, None)
}

fn recheck_updates(app: &AppHandle) {
    let on = app.state::<App>().db.settings().is_ok_and(|v| v.self_update);
    crate::self_update::switched(app, on);
}

pub async fn refresh(app: &AppHandle) -> Result<Option<Build>> {
    let db = &app.state::<App>().db;
    let Some(s) = session(db) else { return Ok(None) };
    match gate::status(&s.token).await {
        Ok(st) => {
            db.set_setting_value(LEASE_KEY, Some(&st.lease))?;
            db.set_setting_value(SEEN_KEY, None)?;
            emit(app);
            restart_if_changed(app);
            Ok(st.latest)
        }
        Err(f @ (gate::Fail::Ended | gate::Fail::NotQa)) => {
            log::info!("QA: the QA server ended this PC's session ({f:?})");
            forget(db)?;
            emit(app);
            restart_if_changed(app);
            Ok(None)
        }
        Err(f) => Err(f.into()),
    }
}

pub async fn status(app: &AppHandle, check: bool) -> Result<QaStatus> {
    if check {
        refresh(app).await?;
    }
    let s = app.state::<App>();
    let visible = visible(&s).await;
    Ok(local(&s, visible))
}

pub fn sign_in(app: &AppHandle) -> Result<()> {
    use tauri_plugin_opener::OpenerExt;
    let url = oauth::begin(CLIENT_ID, now_ms());
    app.opener().open_url(url, None::<&str>).map_err(|e| AppError::Internal(e.to_string()))
}

pub async fn sign_out(app: &AppHandle) -> Result<QaStatus> {
    let db = &app.state::<App>().db;
    let ended = session(db);
    forget(db)?;
    log::info!("QA: signed out");
    if let Some(s) = ended {
        tauri::async_runtime::spawn(async move { gate::logout(&s.token).await });
    }
    recheck_updates(app);
    status(app, false).await
}

pub fn callback(app: &AppHandle, link: &str) {
    match oauth::finish(link, now_ms()) {
        oauth::Callback::Ignored => {}
        oauth::Callback::Cancelled => {
            let _ = app.emit(QA_FAILED_EVENT, tr!("Sign-in was cancelled."));
        }
        oauth::Callback::Code { code, verifier, nonce } => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = complete(&app, &code, &verifier, &nonce).await {
                    report_failed(&app, &e);
                }
            });
        }
    }
}

fn report_failed(app: &AppHandle, e: &AppError) {
    log::info!("QA sign-in failed: {e}");
    let _ = app.emit(QA_FAILED_EVENT, e.to_string());
}

fn not_while_updating(s: &App) -> Result<()> {
    if s.self_update.installing() {
        return Err(AppError::Invalid(tr!("RoALT is already being updated.")));
    }
    Ok(())
}

async fn complete(app: &AppHandle, code: &str, verifier: &str, nonce: &str) -> Result<()> {
    let s = app.state::<App>();
    not_while_updating(&s)?;
    signed_in(app, gate::login(code, verifier, nonce, &install(&s.db)?).await?).await
}

pub async fn start_code(app: &AppHandle, user_id: i64) -> Result<QaCode> {
    let started = gate::start_code(user_id, &install(&app.state::<App>().db)?).await?;
    *CODE_TICKET.lock().unwrap_or_else(|e| e.into_inner()) = Some(started.ticket);
    Ok(QaCode { code: started.code, user: started.user })
}

pub async fn finish_code(app: &AppHandle) -> Result<()> {
    not_while_updating(&app.state::<App>())?;
    let ticket = CODE_TICKET.lock().unwrap_or_else(|e| e.into_inner()).clone().ok_or(gate::Fail::CodeExpired)?;
    let login = gate::login_with_code(&ticket).await?;
    if let Err(e) = signed_in(app, login).await {
        report_failed(app, &e);
    }
    Ok(())
}

async fn signed_in(app: &AppHandle, login: gate::Login) -> Result<()> {
    let s = app.state::<App>();
    s.db.set_setting_value(SESSION_KEY, Some(&json(&Session { token: login.token, user: login.user })))?;
    log::info!("QA: signed in");
    let latest = refresh(app).await?;
    recheck_updates(app);
    if !BUILD && latest.is_some_and(|b| crate::self_update::newer_than_this(&b.version)) {
        let _ = app.emit(QA_SWITCHING_EVENT, ());
        crate::self_update::install(app).await?;
    }
    Ok(())
}

pub fn joining(db: &Db) -> Result<()> {
    db.set_setting_value(STABLE_SCHEMA_KEY, Some(&db.schema_version()?.to_string()))?;
    restore::take_preqa(db)
}

pub async fn back_to_stable(app: &AppHandle, start_fresh: bool) -> Result<()> {
    let s = app.state::<App>();
    let planned = way_back(&s, start_fresh)?;
    crate::self_update::install_stable(app, |stable| {
        let data = match planned {
            _ if crate::self_update::newer_than_this(stable) => restore::Data::Keep,
            Some(data) => data,
            None => {
                return Err(AppError::Invalid(tr!(
                    "This data was made by a QA build, and stable RoALT can't open it. Keep it and wait for the next stable release, or start fresh."
                )));
            }
        };
        log::info!("QA: going back to stable {stable} ({data:?})");
        restore::prepare(&s.db, &s.data_dir, &data)?;
        let token = session(&s.db).map(|s| s.token);
        forget(&s.db)?;
        if let Some(token) = token {
            tauri::async_runtime::spawn(async move { gate::logout(&token).await });
        }
        Ok(())
    })
    .await
}

pub fn apply_pending_restore(data_dir: &Path) -> Result<bool> {
    if BUILD {
        restore::drop_pending(data_dir);
        return Ok(false);
    }
    restore::apply_pending(data_dir, &crate::DB_FILES)
}

pub fn after_restore(db: &Db) {
    if let Err(e) = forget(db) {
        log::error!("QA: the restored data's QA sign-in wasn't cleared: {e}");
    }
}

pub async fn download(s: &App, b: &Build, name: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    let token = session(&s.db).ok_or(gate::Fail::Ended)?.token;
    Ok(gate::download(&token, b, name).await?)
}

fn next_check(lease_exp_s: Option<i64>, locked_with_session: bool, now_ms: i64) -> Duration {
    if locked_with_session {
        return RETRY_LOCKED;
    }
    let until_expiry = lease_exp_s.map(|exp| Duration::from_millis((exp * 1000 - now_ms).max(0) as u64 + 1000));
    until_expiry.map_or(CHECK_EVERY, |d| d.min(CHECK_EVERY))
}

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            if let Err(e) = refresh(&app).await {
                log::info!("QA check failed: {e}");
                emit(&app);
                restart_if_changed(&app);
            }
            let db = &app.state::<App>().db;
            let exp = lease(db).filter(|_| BUILD).map(|(_, exp)| exp);
            let locked_with_session = BUILD && exp.is_none() && session(db).is_some();
            tokio::time::sleep(next_check(exp, locked_with_session, now_ms())).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use p256::ecdsa::{Signature, SigningKey, signature::Signer};

    use super::*;

    #[test]
    fn a_qa_build_remembers_the_data_version_stable_left_once() {
        let dir = std::env::temp_dir().join(format!("roalt-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("roalt.db");
        let fresh = Db::open(&path).unwrap();
        remember_stable_schema(&fresh);
        assert_eq!(read::<i64>(&fresh, STABLE_SCHEMA_KEY), None);
        let latest = fresh.schema_version().unwrap();
        drop(fresh);
        let stable_data = Db::open(&path).unwrap();
        remember_stable_schema(&stable_data);
        assert_eq!(read::<i64>(&stable_data, STABLE_SCHEMA_KEY), Some(latest));
        stable_data.set_setting_value(STABLE_SCHEMA_KEY, Some("3")).unwrap();
        remember_stable_schema(&stable_data);
        assert_eq!(read::<i64>(&stable_data, STABLE_SCHEMA_KEY), Some(3));
        drop(stable_data);
        let _ = std::fs::remove_dir_all(&dir);
    }

    const INSTALL: &str = "6f1c2c4e-8a3b-4d2e-9f00-1234567890ab";
    const NOW: i64 = 1_800_000_000;

    fn test_key() -> (SigningKey, [u8; 64]) {
        let sk = SigningKey::from_slice(&[7u8; 32]).unwrap();
        let point = sk.verifying_key().to_encoded_point(false);
        (sk, point.as_bytes()[1..].try_into().unwrap())
    }

    fn sign(sk: &SigningKey, claims: &str) -> String {
        let body = URL_SAFE_NO_PAD.encode(claims);
        let sig: Signature = sk.sign(body.as_bytes());
        format!("{body}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()))
    }

    fn claims(install: &str, iat: i64, exp: i64) -> String {
        format!(r#"{{"v":1,"sub":"4864506063","name":"owner","install":"{install}","iat":{iat},"exp":{exp}}}"#)
    }

    #[test]
    fn a_lease_holds_only_while_signed_fresh_and_for_this_install() {
        let (sk, pk) = test_key();
        let good = sign(&sk, &claims(INSTALL, NOW, NOW + 72 * 3600));
        let user = QaUser { id: "4864506063".into(), name: "owner".into() };
        assert_eq!(lease_user(&good, &pk, INSTALL, NOW, 0), Some((user, NOW + 72 * 3600)));
        assert!(lease_user(&good, &pk, INSTALL, NOW + 72 * 3600 - 1, 0).is_some(), "until the last second");
        assert_eq!(lease_user(&good, &pk, INSTALL, NOW + 72 * 3600, 0), None, "expired");
        assert!(lease_user(&good, &pk, INSTALL, NOW - CLOCK_SLACK_S, 0).is_some(), "a clock a little behind");
        assert_eq!(lease_user(&good, &pk, INSTALL, NOW - CLOCK_SLACK_S - 1, 0), None, "clock set back");
        assert_eq!(lease_user(&good, &pk, "00000000-0000-4000-8000-000000000000", NOW, 0), None, "another install");
        assert_eq!(lease_user(&good, &hex_key(LEASE_PUBLIC_KEY), INSTALL, NOW, 0), None, "not the server's key");

        let (body, sig) = good.split_once('.').unwrap();
        let longer = URL_SAFE_NO_PAD.encode(claims(INSTALL, NOW, NOW + 999 * 3600));
        assert_eq!(lease_user(&format!("{longer}.{sig}"), &pk, INSTALL, NOW + 100 * 3600, 0), None, "tampered claims");
        let mut flipped = URL_SAFE_NO_PAD.decode(sig).unwrap();
        flipped[5] ^= 1;
        assert_eq!(lease_user(&format!("{body}.{}", URL_SAFE_NO_PAD.encode(flipped)), &pk, INSTALL, NOW, 0), None, "tampered signature");
        for bad in ["", ".", body, "x.y", &format!("{body}.{sig}.x")] {
            assert_eq!(lease_user(bad, &pk, INSTALL, NOW, 0), None, "{bad:?}");
        }
        let v2 = sign(&sk, &claims(INSTALL, NOW, NOW + 3600).replace(r#""v":1"#, r#""v":2"#));
        assert_eq!(lease_user(&v2, &pk, INSTALL, NOW, 0), None, "unknown lease version");
    }

    #[test]
    fn a_clock_set_back_after_a_check_ends_the_lease() {
        let (sk, pk) = test_key();
        let good = sign(&sk, &claims(INSTALL, NOW, NOW + 72 * 3600));
        assert!(lease_user(&good, &pk, INSTALL, NOW + 3600, NOW + 3600).is_some());
        assert!(lease_user(&good, &pk, INSTALL, NOW + 3600 - CLOCK_SLACK_S, NOW + 3600).is_some(), "a little drift");
        assert_eq!(lease_user(&good, &pk, INSTALL, NOW + 10, NOW + 3600), None, "clock set back after RoALT saw a later time");
    }

    #[test]
    fn the_install_id_is_tied_to_the_pc() {
        let id = bound("random", "machine-a");
        assert_eq!(id, bound("random", "machine-a"));
        assert_ne!(id, bound("random", "machine-b"), "a copied database on another PC gets another id");
        assert_eq!(uuid::Uuid::parse_str(&id).unwrap().get_version_num(), 4, "the QA server takes it as a UUID");
    }

    #[test]
    fn a_qa_build_checks_again_when_its_lease_runs_out() {
        let now_ms = NOW * 1000;
        assert_eq!(next_check(None, false, now_ms), CHECK_EVERY);
        assert_eq!(next_check(Some(NOW + 72 * 3600), false, now_ms), CHECK_EVERY);
        assert_eq!(next_check(Some(NOW + 60), false, now_ms), Duration::from_secs(61));
        assert_eq!(next_check(Some(NOW - 60), false, now_ms), Duration::from_secs(1));
        assert_eq!(next_check(None, true, now_ms), RETRY_LOCKED, "locked but signed in: try again soon");
    }

    #[test]
    fn the_lease_key_is_a_point_on_the_curve() {
        let mut sec1 = vec![4u8];
        sec1.extend_from_slice(&hex_key(LEASE_PUBLIC_KEY));
        assert!(p256::ecdsa::VerifyingKey::from_sec1_bytes(&sec1).is_ok());
    }

    #[cfg(windows)]
    #[test]
    fn the_channel_shows_for_qa_the_owner_and_signed_in_pcs() {
        let db = Db::open_in_memory().unwrap();
        let ids = [1, 2];
        assert_eq!(known_visible(&db, &ids, NOW), None, "ask Roblox");
        assert_eq!(known_visible(&db, &[1, OWNER_ID], NOW), Some(true), "the owner's account");
        remember(&db, Seen { until: NOW + VISIBLE_FOR_MS, ids: ids.to_vec(), visible: true });
        assert_eq!(known_visible(&db, &ids, NOW + VISIBLE_FOR_MS - 1), Some(true), "remembered for a day");
        assert_eq!(known_visible(&db, &ids, NOW + VISIBLE_FOR_MS), None, "then asked again");
        assert_eq!(known_visible(&db, &[1, 2, 3], NOW), None, "asked again when accounts change");
        remember(&db, Seen { until: NOW + RETRY_FAILED_MS, ids: ids.to_vec(), visible: false });
        assert_eq!(known_visible(&db, &ids, NOW + RETRY_FAILED_MS), None, "a failed lookup is retried after an hour");
        assert_eq!(known_visible(&db, &ids, NOW), Some(false));
        db.set_setting_value(SESSION_KEY, Some(&json(&Session { token: "t".into(), user: QaUser { id: "5".into(), name: "n".into() } }))).unwrap();
        assert_eq!(known_visible(&db, &ids, NOW), Some(true), "signed in");
        forget(&db).unwrap();
        assert_eq!(known_visible(&db, &ids, NOW), Some(BUILD));
    }
}
