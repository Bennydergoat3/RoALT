use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::App;
use crate::commands::{self, SessionOp};
use crate::model::{AccountStatus, AccountSummary, InstanceState};

const SIGN_IN_FIRST: Duration = Duration::from_secs(90);
const SIGN_IN_EVERY: Duration = Duration::from_secs(6 * 3600);
const SIGN_IN_RETRY: Duration = Duration::from_secs(5 * 60);
const JUST_CHECKED_MS: i64 = 10 * 60_000;
const REFRESH_EVERY_MS: i64 = 3 * 86_400_000;
const REFRESH_GAP: Duration = Duration::from_secs(5);

pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SIGN_IN_FIRST).await;
        loop {
            let wait = if sign_ins(&app).await { SIGN_IN_EVERY } else { SIGN_IN_RETRY };
            tokio::time::sleep(wait).await;
        }
    });
}

async fn sign_ins(app: &AppHandle) -> bool {
    let s = app.state::<App>();
    if !s.db.settings().is_ok_and(|v| v.sign_in_watch) || s.vault.is_locked() || s.bulk.any_busy() {
        return false;
    }
    s.store_rotated_later();
    let stale = commands::now_ms() - JUST_CHECKED_MS;
    let ids: Vec<i64> = match s.db.accounts() {
        Ok(list) => list.into_iter().filter(|a| a.status != AccountStatus::Invalid && a.status_checked_at.is_none_or(|t| t < stale)).map(|a| a.id).collect(),
        Err(e) => {
            log::info!("sign-in watch: accounts unreadable: {e}");
            return false;
        }
    };
    if !ids.is_empty() {
        log::debug!("sign-in watch: checking {} accounts", ids.len());
        if let Err(e) = commands::validate_accounts(app, &s, Some(ids)).await {
            log::info!("sign-in watch: not checked: {e}");
            return false;
        }
    }
    refresh_sessions(app, &s).await;
    true
}

async fn refresh_sessions(app: &AppHandle, s: &App) {
    if !s.db.settings().is_ok_and(|v| v.refresh_sessions && v.sign_in_watch) {
        return;
    }
    let Ok(accounts) = s.db.accounts() else { return };
    let live = s.tracker.list();
    let busy = |id| live.iter().any(|i| i.account_id == id && i.state != InstanceState::Exited);
    for id in due_for_refresh(&accounts, &busy, commands::now_ms()) {
        if s.vault.is_locked() || s.bulk.any_busy() || crate::webview::browsing(app) {
            return;
        }
        match commands::swap_session(app, s, id, SessionOp::Refresh).await {
            Ok(()) => log::info!("sign-in watch: refreshed the session of account {id}"),
            Err(e) => log::info!("sign-in watch: session of account {id} not refreshed: {e}"),
        }
        tokio::time::sleep(REFRESH_GAP).await;
    }
}

fn due_for_refresh(accounts: &[AccountSummary], busy: &dyn Fn(i64) -> bool, now: i64) -> Vec<i64> {
    let mut due: Vec<&AccountSummary> = accounts
        .iter()
        .filter(|a| a.status == AccountStatus::Valid && a.refreshed_at.unwrap_or(0) < now - REFRESH_EVERY_MS && !busy(a.id))
        .collect();
    due.sort_by_key(|a| a.refreshed_at.unwrap_or(0));
    due.into_iter().map(|a| a.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: i64, status: AccountStatus, refreshed_at: Option<i64>) -> AccountSummary {
        AccountSummary {
            id,
            user_id: id,
            username: String::new(),
            display_name: String::new(),
            alias: String::new(),
            notes: String::new(),
            favourite: false,
            sort_order: 0,
            group_ids: vec![],
            status,
            status_checked_at: None,
            created_at: 0,
            allow_disconnect: false,
            launch_args: None,
            discord_muted: false,
            fps_cap: None,
            full_quality: false,
            main: false,
            custom_flags: Default::default(),
            client_limits: None,
            profile: None,
            refreshed_at,
            standing: Default::default(),
            standing_until: None,
            rejoin_same_server: false,
        }
    }

    #[test]
    fn due_for_refresh_takes_idle_signed_in_accounts_oldest_first() {
        let now = 10 * REFRESH_EVERY_MS;
        let accounts = [
            account(1, AccountStatus::Valid, Some(now - REFRESH_EVERY_MS - 5)),
            account(2, AccountStatus::Valid, None),
            account(3, AccountStatus::Invalid, None),
            account(4, AccountStatus::Valid, Some(now - 1000)),
            account(5, AccountStatus::Valid, None),
            account(6, AccountStatus::Challenged, None),
            account(7, AccountStatus::Valid, Some(now - 2 * REFRESH_EVERY_MS)),
        ];
        assert_eq!(due_for_refresh(&accounts, &|id| id == 5, now), vec![2, 7, 1]);
    }
}
