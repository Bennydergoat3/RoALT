use std::sync::Arc;
use std::time::SystemTime;

use aerozine::brand::{Layer, Pt, Shape};
use aerozine::model::{Account, Failure, LaunchEvent, Server};
use aerozine::{Brand, Events, Found, Look};
use tauri::{AppHandle, Manager};

use crate::App;
use crate::error::AppError;
use crate::model::{LaunchInfo, LaunchTarget, Launcher, LookBase, Settings, Theme};

const HEADSHOT_FRESH: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

const MARK: &[Layer] = &[
    Layer { shapes: &[Shape::Rect { x: 1.0, y: 1.0, w: 9.0, h: 9.0, r: 1.6 }], color: 0xf5f5f5, turn: None },
    Layer {
        shapes: &[Shape::Rect { x: 7.5, y: 7.5, w: 8.0, h: 8.0, r: 1.6 }, Shape::Rect { x: 10.3, y: 10.3, w: 2.4, h: 2.4, r: 0.5 }],
        color: 0x949494,
        turn: Some((15.0, Pt(11.5, 11.5))),
    },
];

pub fn wanted(launcher: Launcher, benchmarking: bool) -> bool {
    launcher == Launcher::Aerozine && !benchmarking
}

pub fn show(app: &AppHandle, v: &Settings, account_id: i64, target: &LaunchTarget) -> Option<Events> {
    if !crate::platform::caps().launch_card || !wanted(v.launcher, crate::bench::run::running()) {
        return None;
    }
    let card = aerozine::show(look(v), brand(app));
    let _ = card.send(LaunchEvent::Clicked(aerozine::now_ms()));
    let _ = card.send(LaunchEvent::Server(server_of(target)));
    if let Some(place) = place_of(target) {
        game(app, place, card.clone());
    }
    if let LaunchTarget::FollowUser { user_id } = target {
        friend(app, *user_id, card.clone());
    }
    account(app, account_id, &card);
    Some(card)
}

pub fn failed(s: &App, card: Option<&Events>, e: &AppError) {
    let Some(card) = card else { return };
    let failure = if crate::qa::locked(&s.db) {
        Failure::QaBlocked
    } else if super::client::find().is_err() {
        Failure::NotInstalled
    } else {
        Failure::Blocked(e.message())
    };
    let _ = card.send(LaunchEvent::Failed(failure));
}

pub fn follow(app: &AppHandle, card: Option<Events>, info: &LaunchInfo, target: &LaunchTarget, since: SystemTime) {
    let Some(card) = card else { return };
    let _ = card.send(LaunchEvent::Spawned { at_ms: info.started_at, pid: info.pid });
    let Some(logs) = crate::instances::logwatch::logs_dir() else {
        let _ = card.send(LaunchEvent::Dismiss);
        return;
    };
    let f = aerozine::Follow { logs, browser_tracker_id: info.browser_tracker_id, since, via_bootstrapper: info.via_bootstrapper, place_known: place_of(target).is_some() };
    let (pid, pid_start, app) = (info.pid, info.pid_start, app.clone());
    let exited = move || {
        use crate::instances::process;
        pid_start.is_some_and(|t| t != process::UNREAD_START && process::start_time(pid) != Some(t))
    };
    let started = std::thread::Builder::new().name("launch-follow".into()).spawn(move || {
        aerozine::follow(&f, &card, exited, |found| match found {
            Found::Place(place) => game(&app, place, card.clone()),
            Found::Datacenter { id, server } => region(&app, id, server, card.clone()),
        });
    });
    if let Err(e) = started {
        log::warn!("launch card: the launch isn't followed: {e}");
    }
}

fn brand(app: &AppHandle) -> Brand {
    let app = app.clone();
    Brand { name: "RoALT".into(), view: 18.0, mark: MARK, open: Some(Arc::new(move || crate::tray::show_main(&app))) }
}

fn look(v: &Settings) -> Look {
    let light = match v.theme {
        Theme::Dark => Some(false),
        Theme::Light => Some(true),
        Theme::System => None,
        Theme::Custom => Some(v.look.base == LookBase::Light),
    };
    Look { light, corners: v.corners, accent: v.accent.clone(), language: crate::i18n::current().to_owned(), reduced: None }
}

fn server_of(target: &LaunchTarget) -> Server {
    match target {
        LaunchTarget::Server { .. } => Server::Specific,
        LaunchTarget::PrivateLink { .. } | LaunchTarget::PrivateAccess { .. } => Server::Private,
        LaunchTarget::ShareLink { link_type, .. } if link_type == "Server" => Server::Private,
        LaunchTarget::FollowUser { .. } => Server::Friend(None),
        LaunchTarget::Place { .. } | LaunchTarget::Universe { .. } | LaunchTarget::ShareLink { .. } | LaunchTarget::ShareLinkV2 { .. } => Server::Public,
    }
}

fn place_of(t: &LaunchTarget) -> Option<i64> {
    match t {
        LaunchTarget::Place { place_id, .. } | LaunchTarget::Server { place_id, .. } | LaunchTarget::PrivateLink { place_id, .. } | LaunchTarget::PrivateAccess { place_id, .. } => {
            Some(*place_id)
        }
        LaunchTarget::ShareLink { .. } | LaunchTarget::ShareLinkV2 { .. } | LaunchTarget::Universe { .. } | LaunchTarget::FollowUser { .. } => None,
    }
}

fn game(app: &AppHandle, place_id: i64, tx: Events) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let data_dir = app.state::<App>().data_dir.clone();
        let cached = aerozine::game::cached(&data_dir, place_id, aerozine::now_ms());
        let (had, fresh) = (cached.is_some(), cached.as_ref().is_some_and(|(_, fresh)| *fresh));
        if let Some((g, _)) = cached {
            let _ = tx.send(LaunchEvent::Game(g));
        }
        if fresh {
            return;
        }
        match aerozine::game::fetch(&data_dir, place_id).await {
            Some(g) => drop(tx.send(LaunchEvent::Game(g))),
            None if !had => drop(tx.send(LaunchEvent::GameFailed(place_id))),
            None => {}
        }
    });
}

fn region(app: &AppHandle, id: u32, server: Option<std::net::Ipv4Addr>, tx: Events) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let data_dir = app.state::<App>().data_dir.clone();
        let _ = tx.send(LaunchEvent::Region(aerozine::region::name(&data_dir, id, server, aerozine::now_ms()).await));
    });
}

fn friend(app: &AppHandle, user_id: i64, tx: Events) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        match app.state::<App>().api.user_details(0, None, user_id).await {
            Ok(u) => drop(tx.send(LaunchEvent::Server(Server::Friend(Some(u.display_name))))),
            Err(e) => log::debug!("launch card: the friend's name wasn't found: {e}"),
        }
    });
}

fn account(app: &AppHandle, account_id: i64, tx: &Events) {
    let s = app.state::<App>();
    let Ok(a) = s.db.account(account_id) else { return };
    let name = if a.alias.trim().is_empty() { a.display_name } else { a.alias };
    let user_id = a.user_id;
    let file = aerozine::game::headshot_file(&s.data_dir, user_id);
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    let headshot = age.is_some().then(|| file.clone());
    let _ = tx.send(LaunchEvent::Account(Account { user_id, name: name.clone(), color: None, headshot }));
    if age.is_some_and(|a| a < HEADSHOT_FRESH) {
        return;
    }
    let (app, tx) = (app.clone(), tx.clone());
    tauri::async_runtime::spawn(async move {
        let url = app.state::<App>().api.headshots(&[user_id]).await.ok().and_then(|mut h| h.remove(&user_id));
        if let Some(headshot) = aerozine::game::save(url, file).await {
            let _ = tx.send(LaunchEvent::Account(Account { user_id, name, color: None, headshot: Some(headshot) }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_shows_unless_turned_off_or_benchmarking() {
        assert!(wanted(Launcher::Aerozine, false));
        assert!(!wanted(Launcher::Roblox, false), "Roblox's launcher: the 1.8.0 launch, no card");
        assert!(!wanted(Launcher::Aerozine, true), "a capacity benchmark measures without it");
    }

    #[test]
    fn server_chip_and_place_from_the_target() {
        assert_eq!(server_of(&LaunchTarget::Place { place_id: 1, launch_data: None }), Server::Public);
        assert_eq!(server_of(&LaunchTarget::Server { place_id: 1, job_id: "j".into() }), Server::Specific);
        assert_eq!(server_of(&LaunchTarget::PrivateAccess { place_id: 1, access_code: "c".into() }), Server::Private);
        assert_eq!(server_of(&LaunchTarget::FollowUser { user_id: 3 }), Server::Friend(None));
        assert_eq!(place_of(&LaunchTarget::PrivateLink { place_id: 6, link_code: "x".into() }), Some(6));
        assert_eq!(place_of(&LaunchTarget::FollowUser { user_id: 1 }), None);
    }

    #[test]
    fn settings_from_older_versions_still_load() {
        let old: Settings = serde_json::from_str(r#"{"askBrowserLinks":true,"stayInTrayAfterLink":false,"layoutMonitor":"DISPLAY1","theme":"light"}"#).unwrap();
        assert_eq!(old.launcher, Launcher::Aerozine);
        assert_eq!(old.launch_monitor, "", "a pick made for the layout alone does not decide where games open");
        assert_eq!(look(&old).light, Some(true));
    }
}
