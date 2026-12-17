//! A 429 waits for `x-ratelimit-reset`, not `retry-after`.

pub mod endpoints;
#[cfg(test)]
mod tests;
pub mod types;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use reqwest::header::{ACCEPT, COOKIE, HeaderMap, HeaderValue, ORIGIN, REFERER, RETRY_AFTER, SET_COOKIE};
use reqwest::{Method, StatusCode, Url};
use serde::de::DeserializeOwned;
use serde_json::Value;
use zeroize::Zeroizing;

use crate::commands::lock;
use crate::error::{AppError, Result};
use crate::vault::Secret;
use types::{
    AgeRecommendation, AuthenticatedUser, BadgePage, CollectiblePage, Data, FriendOnline, FriendStatus, FriendStatusRow, Game, GameDetails, GroupRoleRow,
    GroupRow, Holding, IdPage, Listed, PassPage, Presences, PrivateServerList, Profiles, RobloxBadgeRow, ServerList,
    ShareLinkResolution, ShareLinkV2, SocialCounts, Thumbnails, TwoStepConfig, UniverseRow, UserDetails, UserGamePage,
    UserPresence, VoteRow,
};
use crate::model::{Feature, RobuxKind, RobuxTotals, RobuxTransaction, Standing};

pub type RotationSink = Arc<dyn Fn(i64, Secret) + Send + Sync>;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";
const MAX_ATTEMPTS: u32 = 3;
const CSRF: &str = "x-csrf-token";
const CHALLENGE: &str = "rblx-challenge-id";
const CHALLENGE_TYPE: &str = "rblx-challenge-type";
const MODERATED: &str = "User is moderated";
const TICKET_HEADER: &str = "rbx-authentication-ticket";
const HEADSHOT_RETRIES: u32 = 5;
#[cfg(not(test))]
const HEADSHOT_STEP: Duration = Duration::from_millis(500);
#[cfg(test)]
const HEADSHOT_STEP: Duration = Duration::from_millis(1);
const MAX_LIST_PAGES: usize = 5;
const MAX_INVENTORY_PAGES: usize = 50;
/// Between inventory pages: Roblox throttles inventory hard.
#[cfg(not(test))]
const PAGE_GAP: Duration = Duration::from_secs(1);
#[cfg(test)]
const PAGE_GAP: Duration = Duration::from_millis(1);
/// Roblox's 2-step `mediaType` enum, by value.
const MEDIA_TYPES: [&str; 8] =
    ["Email", "SMS", "Authenticator", "RecoveryCode", "SecurityKey", "CrossDevice", "Password", "Passkey"];

type Reply = (HeaderMap, Vec<u8>, Option<Secret>);

struct Window {
    remaining: u64,
    reset_at: Instant,
}

pub struct Client {
    http: std::result::Result<reqwest::Client, String>,
    on_rotate: RotationSink,
    base: Option<String>,
    csrf: Mutex<HashMap<i64, String>>,
    windows: Mutex<HashMap<&'static str, Window>>,
}

impl Client {
    pub fn new(on_rotate: RotationSink) -> Client {
        Client::with_base(on_rotate, None)
    }

    fn with_base(on_rotate: RotationSink, base: Option<String>) -> Client {
        let accept = HeaderValue::from_static("application/json, text/plain, */*");
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .default_headers(HeaderMap::from_iter([(ACCEPT, accept)]))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(8)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_nodelay(true)
            .http2_keep_alive_interval(Duration::from_secs(30))
            .http2_keep_alive_while_idle(true)
            .build()
            .map_err(|e| e.without_url().to_string())
            .inspect_err(|e| log::error!("Roblox http client unavailable: {e}"));
        Client { http, on_rotate, base, csrf: Mutex::default(), windows: Mutex::default() }
    }

    /// The only reliable cookie check.
    pub async fn authenticated_user(&self, account_id: i64, cookie: &Secret) -> Result<(AuthenticatedUser, Option<Secret>)> {
        let url = endpoints::USERS_AUTHENTICATED;
        let (_, body, rotated) = self.request(Method::GET, url, url, None, account_id, Some(cookie)).await?;
        Ok((json(&body)?, rotated))
    }

    /// With a cookie the limit is higher than anonymous: 30/min.
    pub async fn user_details(&self, account_id: i64, cookie: Option<&Secret>, user_id: i64) -> Result<UserDetails> {
        self.get(endpoints::USER, &endpoints::fill(endpoints::USER, user_id), account_id, cookie).await
    }

    /// ≤100 ids per call; Roblox answers `Pending` for headshots it is still making.
    pub async fn headshots(&self, user_ids: &[i64]) -> Result<HashMap<i64, String>> {
        let mut out = HashMap::new();
        for chunk in valid_ids(user_ids).chunks(100) {
            let mut pending = chunk.to_vec();
            for retry in 0..=HEADSHOT_RETRIES {
                if retry > 0 {
                    tokio::time::sleep(HEADSHOT_STEP * retry).await;
                }
                let url = endpoints::fill(endpoints::HEADSHOTS, csv(&pending));
                let page: Thumbnails = match self.get(endpoints::HEADSHOTS, &url, 0, None).await {
                    Ok(p) => p,
                    Err(e) if retry > 0 => {
                        log::debug!("headshots: retry {retry} for {} pending id(s) failed: {e}", pending.len());
                        break;
                    }
                    Err(e) => return Err(e),
                };
                pending = sort_thumbnails(page, &mut out);
                if pending.is_empty() {
                    break;
                }
            }
        }
        Ok(out)
    }

    pub async fn robux(&self, account_id: i64, cookie: &Secret) -> Result<i64> {
        let url = endpoints::CURRENCY;
        field(self.get(url, url, account_id, Some(cookie)).await?, "robux")
    }

    /// The body is a bare JSON boolean; Roblox marked the endpoint for removal.
    pub async fn premium(&self, account_id: i64, cookie: &Secret, user_id: i64) -> Result<bool> {
        self.get(endpoints::PREMIUM, &endpoints::fill(endpoints::PREMIUM, user_id), account_id, Some(cookie)).await
    }

    /// ≤200 ids per call.
    pub async fn plus(&self, user_ids: &[i64]) -> Result<HashMap<i64, bool>> {
        let (url, mut out) = (endpoints::PROFILES, HashMap::new());
        for chunk in valid_ids(user_ids).chunks(200) {
            let body = serde_json::json!({ "userIds": chunk, "fields": ["hasRobloxSubscription"] });
            let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), 0, None).await?;
            let page: Profiles = json(&bytes)?;
            let (rows, before) = (page.profile_details.len(), out.len());
            out.extend(page.profile_details.into_iter().filter_map(|p| Some((p.user_id, p.has_roblox_subscription?))));
            if out.len() - before < rows {
                log::debug!("plus: {} of {rows} profile(s) without hasRobloxSubscription", rows - (out.len() - before));
            }
        }
        Ok(out)
    }

    pub async fn social_counts(&self, user_id: i64) -> Result<SocialCounts> {
        let count = move |route: &'static str| async move {
            field::<i64>(self.get(route, &endpoints::fill(route, user_id), 0, None).await?, "count")
        };
        let (friends, followers, following) = tokio::try_join!(
            count(endpoints::FRIENDS_COUNT),
            count(endpoints::FOLLOWERS_COUNT),
            count(endpoints::FOLLOWINGS_COUNT)
        )?;
        Ok(SocialCounts { friends, followers, following })
    }

    /// ≤50 ids per call.
    pub async fn presence(&self, account_id: i64, cookie: &Secret, user_ids: &[i64]) -> Result<Vec<UserPresence>> {
        let (url, mut out) = (endpoints::PRESENCE, Vec::new());
        for chunk in valid_ids(user_ids).chunks(50) {
            let body = serde_json::json!({ "userIds": chunk });
            let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), account_id, Some(cookie)).await?;
            out.extend(json::<Presences>(&bytes)?.user_presences);
        }
        Ok(out)
    }

    pub async fn email_verified(&self, account_id: i64, cookie: &Secret) -> Result<bool> {
        let url = endpoints::EMAIL;
        field(self.get(url, url, account_id, Some(cookie)).await?, "verified")
    }

    pub async fn age_checked(&self, account_id: i64, cookie: &Secret) -> Result<bool> {
        let url = endpoints::AGE_VERIFIED;
        field(self.get(url, url, account_id, Some(cookie)).await?, "isVerified")
    }

    pub async fn pin_enabled(&self, account_id: i64, cookie: &Secret) -> Result<bool> {
        let url = endpoints::PIN;
        field(self.get(url, url, account_id, Some(cookie)).await?, "isEnabled")
    }

    pub async fn phone_verified(&self, account_id: i64, cookie: &Secret) -> Result<bool> {
        let url = endpoints::PHONE;
        let v: Value = self.get(url, url, account_id, Some(cookie)).await?;
        if v.get("phone").is_some_and(Value::is_null) {
            return Ok(false);
        }
        field(v, "isVerified")
    }

    /// `mediaType` may arrive as a number or a string.
    pub async fn two_step_methods(&self, account_id: i64, cookie: &Secret, user_id: i64) -> Result<Vec<String>> {
        let url = endpoints::fill(endpoints::TWO_STEP, user_id);
        let config: TwoStepConfig = self.get(endpoints::TWO_STEP, &url, account_id, Some(cookie)).await?;
        Ok(enabled_methods(config))
    }

    pub async fn not_approved(&self, account_id: i64, cookie: &Secret) -> Result<Value> {
        let url = endpoints::NOT_APPROVED;
        self.get(url, url, account_id, Some(cookie)).await
    }

    async fn get<T: DeserializeOwned>(
        &self,
        route: &'static str,
        url: &str,
        account_id: i64,
        cookie: Option<&Secret>,
    ) -> Result<T> {
        let (_, body, _) = self.request(Method::GET, route, url, None, account_id, cookie).await?;
        json(&body)
    }

    pub async fn client_assertion(&self, account_id: i64, cookie: &Secret) -> Result<Value> {
        let url = endpoints::CLIENT_ASSERTION;
        self.get(url, url, account_id, Some(cookie)).await
    }

    pub async fn warm_csrf(&self, account_id: i64, cookie: &Secret) {
        let _ = self.client_assertion(account_id, cookie).await;
    }

    /// Needs Referer/Origin www.roblox.com; the ticket is the `rbx-authentication-ticket` response header.
    pub async fn authentication_ticket(&self, account_id: i64, cookie: &Secret, assertion: Option<&Value>) -> Result<Secret> {
        let (url, empty) = (endpoints::AUTH_TICKET, Value::Object(Default::default()));
        let body = assertion.unwrap_or(&empty);
        let (headers, _, _) = self.request(Method::POST, url, url, Some(body), account_id, Some(cookie)).await?;
        let ticket = headers.get(TICKET_HEADER).and_then(|v| v.to_str().ok()).filter(|t| !t.is_empty());
        if ticket.is_none() {
            log::warn!("account {account_id}: auth ticket header missing or unreadable");
        }
        ticket.map(Secret::new).ok_or_else(|| AppError::Roblox("no ticket".into()))
    }

    /// Roblox ends this session and hands out a new cookie.
    pub async fn refresh_session(&self, cookie: &Secret) -> Result<Secret> {
        self.reissue(endpoints::SESSION_REFRESH, cookie).await
    }

    /// Roblox ends every session of the account and hands out a new cookie.
    pub async fn sign_out_others(&self, cookie: &Secret) -> Result<Secret> {
        self.reissue(endpoints::LOGOUT_OTHERS, cookie).await
    }

    async fn reissue(&self, route: &'static str, cookie: &Secret) -> Result<Secret> {
        let body = Value::Object(Default::default());
        let (_, _, rotated) = self.request(Method::POST, route, route, Some(&body), 0, Some(cookie)).await?;
        rotated.ok_or_else(|| AppError::Roblox("no new cookie".into()))
    }

    pub async fn resolve_share_link(&self, account_id: i64, cookie: &Secret, code: &str, link_type: &str) -> Result<ShareLinkResolution> {
        let (url, body) = (endpoints::SHARE_LINK, serde_json::json!({ "linkId": code, "linkType": link_type }));
        let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), account_id, Some(cookie)).await?;
        json(&bytes)
    }

    pub async fn resolve_share_link_v2(&self, account_id: i64, cookie: &Secret, code: &str) -> Result<ShareLinkV2> {
        let (url, body) = (endpoints::SHARE_LINK_V2, serde_json::json!({ "linkId": code }));
        let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), account_id, Some(cookie)).await?;
        json(&bytes)
    }

    pub async fn universe_root_places(&self, universe_ids: &[i64]) -> Result<HashMap<i64, (i64, String)>> {
        Ok(self.games(universe_ids).await?.into_iter().map(|g| (g.universe_id, (g.root_place_id, g.name))).collect())
    }

    /// True when Roblox answers status 12 (client error 524), as for a sub-place with direct access off. A seat Roblox may hold for the answer lapses.
    pub async fn join_refused(&self, account_id: i64, cookie: &Secret, place_id: i64) -> Result<bool> {
        const UNAUTHORIZED: i64 = 12;
        let url = endpoints::JOIN_GAME;
        let attempt = uuid::Uuid::new_v4().to_string();
        let body = serde_json::json!({ "placeId": place_id, "isTeleport": false, "gameJoinAttemptId": attempt });
        let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), account_id, Some(cookie)).await?;
        Ok(field::<i64>(json(&bytes)?, "status")? == UNAUTHORIZED)
    }

    /// Matches previous usernames too.
    pub async fn users_by_name(&self, names: &[String]) -> Result<Vec<AuthenticatedUser>> {
        let (url, mut out) = (endpoints::USERS_BY_NAME, Vec::new());
        for chunk in names.chunks(200) {
            let body = serde_json::json!({ "usernames": chunk, "excludeBannedUsers": true });
            let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), 0, None).await?;
            out.extend(json::<Data<AuthenticatedUser>>(&bytes)?.data);
        }
        Ok(out)
    }

    /// Presence is a PascalCase `UserPresenceType` string.
    pub async fn friends_online(&self, account_id: i64, cookie: &Secret, user_id: i64) -> Result<Vec<FriendOnline>> {
        let url = endpoints::fill(endpoints::FRIENDS_ONLINE, user_id);
        Ok(self.get::<Data<FriendOnline>>(endpoints::FRIENDS_ONLINE, &url, account_id, Some(cookie)).await?.data)
    }

    /// ≤50 ids per call: Roblox's "too many ids" error states no limit.
    pub async fn friend_statuses(
        &self,
        account_id: i64,
        cookie: &Secret,
        user_id: i64,
        ids: &[i64],
    ) -> Result<HashMap<i64, FriendStatus>> {
        let route = endpoints::FRIEND_STATUSES;
        let mut out = HashMap::new();
        for chunk in valid_ids(ids).chunks(50) {
            let url = format!("{}?userIds={}", endpoints::fill(route, user_id), csv(chunk));
            let page: Data<FriendStatusRow> = self.get(route, &url, account_id, Some(cookie)).await?;
            out.extend(page.data.iter().map(|r| (r.id, FriendStatus::of(&r.status))));
        }
        Ok(out)
    }

    pub async fn request_friendship(&self, account_id: i64, cookie: &Secret, target: i64) -> Result<()> {
        let (route, body) = (endpoints::REQUEST_FRIENDSHIP, Value::Object(Default::default()));
        let url = endpoints::fill(route, target);
        self.request(Method::POST, route, &url, Some(&body), account_id, Some(cookie)).await.map(|_| ())
    }

    pub async fn accept_friend(&self, account_id: i64, cookie: &Secret, requester: i64) -> Result<()> {
        // `{}` rather than no body: a bodyless POST may go out without Content-Length (411).
        let (route, body) = (endpoints::ACCEPT_FRIEND, Value::Object(Default::default()));
        let url = endpoints::fill(route, requester);
        self.request(Method::POST, route, &url, Some(&body), account_id, Some(cookie)).await.map(|_| ())
    }

    /// `limit` must be 10, 25, 50 or 100; Recommended / BestLatency without a cookie get Roblox's 400 code 7.
    #[allow(clippy::too_many_arguments)]
    pub async fn servers_public(
        &self,
        account_id: i64,
        cookie: Option<&Secret>,
        place_id: i64,
        order: crate::model::ServerOrder,
        exclude_full: bool,
        limit: u8,
        cursor: Option<&str>,
    ) -> Result<crate::model::ServerPage> {
        use crate::model::{GameServer, ServerOrder, ServerPage};
        if ![10, 25, 50, 100].contains(&limit) {
            return Err(AppError::Invalid(tr!("A server page holds 10, 25, 50 or 100 servers.")));
        }
        let order_by = match order {
            ServerOrder::OccupancyDesc => "OccupancyDesc",
            ServerOrder::OccupancyAsc => "OccupancyAsc",
            ServerOrder::Recommended => "Recommended",
            ServerOrder::BestLatency => "BestLatency",
        };
        let route = endpoints::SERVERS_PUBLIC;
        let mut url = format!(
            "{}?orderBy={order_by}&excludeFullGames={exclude_full}&limit={limit}",
            endpoints::fill(route, place_id)
        );
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            url.push_str("&cursor=");
            url.push_str(&crate::launcher::uri::encode(c));
        }
        let list: ServerList = self.get(route, &url, account_id, cookie).await?;
        if list.data.is_none() {
            log::debug!("servers_public: place {place_id} answer has no data");
        }
        let rows = list.data.unwrap_or_default();
        let total = rows.len();
        let servers: Vec<GameServer> = rows.into_iter().filter_map(|r| {
            Some(GameServer {
                id: r.id.filter(|id| crate::launcher::target::is_uuid(id))?,
                playing: r.playing?,
                max_players: r.max_players?,
                fps: r.fps,
                ping: r.ping,
                friend_count: r.friend_count,
            })
        }).collect();
        if servers.len() < total {
            log::debug!("servers_public: place {place_id}: {} of {total} row(s) dropped", total - servers.len());
        }
        Ok(ServerPage { servers, next_cursor: list.next_page_cursor.filter(|c| !c.is_empty()) })
    }

    /// Roblox answers `{"universeId": null}` for an unknown place.
    pub async fn place_universe(&self, place_id: i64) -> Result<Option<i64>> {
        if place_id <= 0 {
            return Ok(None);
        }
        let route = endpoints::PLACE_UNIVERSE;
        field(self.get(route, &endpoints::fill(route, place_id), 0, None).await?, "universeId")
    }

    /// ≤50 ids per call.
    pub async fn games(&self, universe_ids: &[i64]) -> Result<Vec<GameDetails>> {
        let mut out = Vec::new();
        for chunk in valid_ids(universe_ids).chunks(50) {
            let url = endpoints::fill(endpoints::GAMES, csv(chunk));
            let page: Data<Game> = self.get(endpoints::GAMES, &url, 0, None).await?;
            let (rows, before) = (page.data.len(), out.len());
            out.extend(page.data.into_iter().filter_map(|g| {
                let group_id = g.creator.as_ref().filter(|c| c.kind.as_deref() == Some("Group")).and_then(|c| c.id);
                let creator_verified = g.creator.as_ref().is_some_and(|c| c.verified);
                Some(GameDetails {
                    universe_id: g.id?,
                    root_place_id: g.root_place_id?,
                    name: g.name.unwrap_or_default(),
                    creator: g.creator.and_then(|c| c.name).unwrap_or_default(),
                    creator_verified,
                    group_id,
                    avatar_type: g.universe_avatar_type.and_then(|v| v.as_str().map(str::to_owned)).filter(|s| !s.is_empty()),
                    copying: g.copying_allowed,
                    playing: g.playing.unwrap_or_default(),
                    visits: g.visits.unwrap_or_default(),
                    max_players: g.max_players.unwrap_or_default(),
                    private_servers: g.create_vip_servers_allowed.unwrap_or_default(),
                    favourites: g.favorited_count.unwrap_or_default(),
                    created: g.created,
                    updated: g.updated,
                    genre: g.genre_l1.or(g.genre).filter(|s| !s.is_empty() && s != "All"),
                    subgenre: g.genre_l2.filter(|s| !s.is_empty()),
                })
            }));
            if out.len() - before < rows {
                log::debug!("games: {} of {rows} row(s) without id or rootPlaceId", rows - (out.len() - before));
            }
        }
        Ok(out)
    }

    /// `session_id` (a uuid) groups the calls of one run, as the website's do.
    pub async fn popular_games(&self, session_id: &str) -> Result<Vec<crate::model::GameSort>> {
        let url = endpoints::fill(endpoints::EXPLORE_SORTS, session_id);
        Ok(popular_of(self.get(endpoints::EXPLORE_SORTS, &url, 0, None).await?))
    }

    pub async fn search(&self, q: &str, session_id: &str) -> Result<(Vec<crate::model::PopularGame>, Vec<crate::model::UserRef>)> {
        let url = endpoints::fill(&endpoints::fill(endpoints::OMNI_SEARCH, crate::launcher::uri::encode(q)), session_id);
        Ok(search_of(self.get(endpoints::OMNI_SEARCH, &url, 0, None).await?))
    }

    pub async fn game_icons(&self, universe_ids: &[i64]) -> (HashMap<i64, String>, bool) {
        self.thumbnails(endpoints::GAME_ICONS, universe_ids).await
    }

    /// ≤100 ids per call; icons Roblox is still making are left out.
    async fn thumbnails(&self, route: &'static str, ids: &[i64]) -> (HashMap<i64, String>, bool) {
        let mut out = HashMap::new();
        let mut complete = true;
        for chunk in valid_ids(ids).chunks(100) {
            let url = endpoints::fill(route, csv(chunk));
            match self.get(route, &url, 0, None).await {
                Ok(page) => {
                    complete &= sort_thumbnails(page, &mut out).is_empty();
                }
                Err(e) => {
                    log::debug!("icons: a call of {} failed: {e}", chunk.len());
                    complete = false;
                }
            }
        }
        (out, complete)
    }

    pub async fn place_icon_large(&self, place_id: i64) -> Option<String> {
        let url = endpoints::fill(endpoints::PLACE_ICON_LARGE, place_id);
        let mut out = HashMap::new();
        sort_thumbnails(self.get(endpoints::PLACE_ICON_LARGE, &url, 0, None).await.inspect_err(|e| log::debug!("large place icon: {e}")).ok()?, &mut out);
        out.remove(&place_id)
    }

    pub async fn game_banner(&self, universe_id: i64) -> Option<String> {
        let url = endpoints::fill(endpoints::GAME_BANNERS, universe_id);
        let rows: Data<types::BannerRow> = self.get(endpoints::GAME_BANNERS, &url, 0, None).await.inspect_err(|e| log::debug!("game banner: {e}")).ok()?;
        banner_of(rows, universe_id)
    }

    pub async fn game_votes(&self, universe_id: i64) -> Result<Option<(i64, i64)>> {
        let route = endpoints::GAME_VOTES;
        let rows: Data<VoteRow> = self.get(route, &endpoints::fill(route, universe_id), 0, None).await?;
        Ok(rows.data.into_iter().find(|r| r.id == Some(universe_id)).map(|r| (r.up_votes.unwrap_or(0), r.down_votes.unwrap_or(0))))
    }

    pub async fn game_passes(&self, universe_id: i64) -> Result<Listed<crate::model::GamePass>> {
        let route = endpoints::GAME_PASSES;
        let mut list = paged("game passes", MAX_LIST_PAGES, Duration::ZERO, |token| {
            let mut url = endpoints::fill(route, universe_id);
            if let Some(t) = token {
                url.push_str("&pageToken=");
                url.push_str(&crate::launcher::uri::encode(&t));
            }
            async move {
                let page: PassPage = self.get(route, &url, 0, None).await?;
                let rows = page.game_passes.unwrap_or_default().into_iter().filter_map(|p| {
                    Some(crate::model::GamePass {
                        id: p.id?,
                        name: p.display_name.or(p.name).unwrap_or_default(),
                        price: p.price.filter(|_| p.is_for_sale == Some(true)),
                        icon_url: None,
                    })
                });
                Ok((rows.collect(), page.next_page_token))
            }
        })
        .await?;
        let (icons, complete) = self.thumbnails(endpoints::PASS_ICONS, &list.items.iter().map(|p| p.id).collect::<Vec<_>>()).await;
        for p in &mut list.items {
            p.icon_url = icons.get(&p.id).cloned();
        }
        list.complete &= complete;
        Ok(list)
    }

    pub async fn game_badges(&self, universe_id: i64) -> Result<Listed<crate::model::GameBadge>> {
        let route = endpoints::GAME_BADGES;
        let mut list = paged("badges", MAX_LIST_PAGES, Duration::ZERO, |cursor| {
            let url = with_cursor(endpoints::fill(route, universe_id), cursor);
            async move {
                let page: BadgePage = self.get(route, &url, 0, None).await?;
                let rows = page.data.unwrap_or_default().into_iter().filter(|b| b.enabled != Some(false)).filter_map(|b| {
                    let stats = b.statistics.unwrap_or_default();
                    Some(crate::model::GameBadge {
                        id: b.id?,
                        name: b.display_name.or(b.name).unwrap_or_default(),
                        awarded: stats.awarded_count.unwrap_or(0),
                        awarded_yesterday: stats.past_day_awarded_count.unwrap_or(0),
                        win_rate: stats.win_rate_percentage.filter(|r| r.is_finite()).unwrap_or(0.0).clamp(0.0, 1.0),
                        icon_url: None,
                    })
                });
                Ok((rows.collect(), page.next_page_cursor))
            }
        })
        .await?;
        let (icons, complete) = self.thumbnails(endpoints::BADGE_ICONS, &list.items.iter().map(|b| b.id).collect::<Vec<_>>()).await;
        for b in &mut list.items {
            b.icon_url = icons.get(&b.id).cloned();
        }
        list.complete &= complete;
        Ok(list)
    }

    pub async fn age_rating(&self, universe_id: i64) -> Result<Option<crate::model::AgeRating>> {
        let url = endpoints::AGE_RATING;
        let body = serde_json::json!({ "universeId": universe_id.to_string() });
        let (_, bytes, _) = self.request(Method::POST, url, url, Some(&body), 0, None).await?;
        let details = json::<AgeRecommendation>(&bytes)?.age_recommendation_details.unwrap_or_default();
        let Some(label) = details.summary.and_then(|s| s.age_recommendation) else { return Ok(None) };
        let Some(name) = label.display_name.filter(|n| !n.is_empty()) else { return Ok(None) };
        let descriptors = details
            .descriptor_usages
            .into_iter()
            .filter(|u| u.contains != Some(false))
            .filter_map(|u| u.descriptor?.display_name.filter(|n| !n.is_empty()))
            .collect();
        Ok(Some(crate::model::AgeRating { label: name, minimum_age: label.minimum_age, descriptors }))
    }

    pub async fn universe_archived(&self, universe_id: i64) -> Result<Option<bool>> {
        let route = endpoints::UNIVERSE;
        Ok(self.get::<UniverseRow>(route, &endpoints::fill(route, universe_id), 0, None).await?.is_archived)
    }

    pub async fn universe_places(&self, universe_id: i64) -> Result<Listed<i64>> {
        let route = endpoints::UNIVERSE_PLACES;
        paged("places", 2, Duration::ZERO, |cursor| {
            let url = with_cursor(endpoints::fill(route, universe_id), cursor);
            async move {
                let page: IdPage = self.get(route, &url, 0, None).await?;
                Ok((page.data.unwrap_or_default().into_iter().filter_map(|r| r.id).collect(), page.next_page_cursor))
            }
        })
        .await
    }

    pub async fn group_members(&self, group_id: i64) -> Result<Option<i64>> {
        let route = endpoints::GROUP;
        Ok(self.get::<GroupRow>(route, &endpoints::fill(route, group_id), 0, None).await?.member_count)
    }

    pub async fn user_groups(&self, user_id: i64) -> Result<Vec<crate::model::PlayerGroup>> {
        let route = endpoints::USER_GROUPS;
        let rows: Data<GroupRoleRow> = self.get(route, &endpoints::fill(route, user_id), 0, None).await?;
        let mut out: Vec<_> = rows
            .data
            .into_iter()
            .filter_map(|r| {
                let (g, role) = (r.group?, r.role.unwrap_or_default());
                Some(crate::model::PlayerGroup {
                    id: g.id?,
                    name: g.name.unwrap_or_default(),
                    role: role.name.unwrap_or_default(),
                    members: g.member_count.unwrap_or(0),
                })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse(g.members));
        Ok(out)
    }

    pub async fn group_role(&self, user_id: i64, group_id: i64) -> Result<Option<i64>> {
        let route = endpoints::USER_GROUPS;
        let rows: Data<GroupRoleRow> = self.get(route, &endpoints::fill(route, user_id), 0, None).await?;
        Ok(rows.data.into_iter().find(|r| r.group.as_ref().and_then(|g| g.id) == Some(group_id)).and_then(|r| r.role?.id))
    }

    pub async fn roblox_badges(&self, user_id: i64) -> Result<Vec<crate::model::RobloxBadge>> {
        let route = endpoints::ROBLOX_BADGES;
        let rows: Vec<RobloxBadgeRow> = self.get(route, &endpoints::fill(route, user_id), 0, None).await?;
        Ok(rows
            .into_iter()
            .filter_map(|b| {
                Some(crate::model::RobloxBadge {
                    id: b.id?,
                    name: b.name.unwrap_or_default(),
                    image_url: b.image_url.filter(|u| is_rbxcdn(u)),
                })
            })
            .collect())
    }

    pub async fn user_games(&self, user_id: i64) -> Result<Listed<crate::model::PlayerGame>> {
        let route = endpoints::USER_GAMES;
        paged("player games", 2, Duration::ZERO, |cursor| {
            let url = with_cursor(endpoints::fill(route, user_id), cursor);
            async move {
                let page: UserGamePage = self.get(route, &url, 0, None).await?;
                let rows = page.data.unwrap_or_default().into_iter().filter_map(|g| {
                    Some(crate::model::PlayerGame {
                        universe_id: g.id?,
                        place_id: g.root_place?.id?,
                        name: g.name.unwrap_or_default(),
                        visits: g.place_visits.unwrap_or(0),
                    })
                });
                Ok((rows.collect(), page.next_page_cursor))
            }
        })
        .await
    }

    pub async fn collectibles(&self, account_id: i64, cookie: &Secret, user_id: i64) -> Result<Listed<Holding>> {
        let route = endpoints::COLLECTIBLES;
        let rows = paged("limiteds", MAX_INVENTORY_PAGES, PAGE_GAP, |cursor| {
            let url = with_cursor(endpoints::fill(route, user_id), cursor);
            async move {
                let page: CollectiblePage = self.get(route, &url, account_id, Some(cookie)).await?;
                Ok((page.data.unwrap_or_default(), page.next_page_cursor))
            }
        })
        .await?;
        let mut held: Vec<Holding> = Vec::new();
        let mut at: HashMap<i64, usize> = HashMap::new();
        for r in rows.items {
            let Some(asset_id) = r.asset_id else { continue };
            match at.get(&asset_id) {
                Some(&i) => held[i].copies += 1,
                None => {
                    at.insert(asset_id, held.len());
                    held.push(Holding { asset_id, name: r.name.unwrap_or_default(), copies: 1, rap: r.recent_average_price.unwrap_or(0).max(0) });
                }
            }
        }
        Ok(Listed { items: held, more: rows.more, complete: rows.complete })
    }

    /// Matched by `targetId`: Roblox doesn't keep the order.
    pub async fn place_icons(&self, place_ids: &[i64]) -> Result<HashMap<i64, String>> {
        let mut out = HashMap::new();
        for chunk in valid_ids(place_ids).chunks(100) {
            let url = endpoints::fill(endpoints::PLACE_ICONS, csv(chunk));
            sort_thumbnails(self.get(endpoints::PLACE_ICONS, &url, 0, None).await?, &mut out);
        }
        Ok(out)
    }

    pub async fn asset_thumbnails(&self, asset_ids: &[i64]) -> Result<HashMap<i64, String>> {
        let mut out = HashMap::new();
        for chunk in valid_ids(asset_ids).chunks(100) {
            let url = endpoints::fill(endpoints::ASSET_THUMBS, csv(chunk));
            sort_thumbnails(self.get(endpoints::ASSET_THUMBS, &url, 0, None).await?, &mut out);
        }
        Ok(out)
    }

    /// Roblox only answers signed in; `accessCode` is present only when this account can join, and the job id may be absent.
    pub async fn private_servers(
        &self,
        account_id: i64,
        cookie: &Secret,
        place_id: i64,
        cursor: Option<&str>,
    ) -> Result<crate::model::PrivateServerPage> {
        use crate::launcher::target::is_uuid;
        use crate::model::{PrivateServer, PrivateServerPage};
        let route = endpoints::SERVERS_PRIVATE;
        let mut url = endpoints::fill(route, place_id) + "?sortOrder=Desc&excludeFullGames=false";
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            url.push_str("&cursor=");
            url.push_str(&crate::launcher::uri::encode(c));
        }
        let list: PrivateServerList = self.get(route, &url, account_id, Some(cookie)).await?;
        let rows = list.data.unwrap_or_default();
        let total = rows.len();
        let (mut bad_job, mut bad_code) = (0usize, 0usize);
        let servers: Vec<PrivateServer> = rows.into_iter().filter_map(|r| {
            let (owner_id, owner_name) = r.owner.map_or((None, None), |o| (o.id, o.name));
            bad_job += usize::from(r.id.as_deref().is_some_and(|id| !is_uuid(id)));
            bad_code += usize::from(r.access_code.as_deref().is_some_and(|c| !is_uuid(c)));
            Some(PrivateServer {
                vip_server_id: r.vip_server_id?,
                name: r.name.unwrap_or_default(),
                owner_id,
                owner_name,
                playing: r.playing.unwrap_or_default(),
                max_players: r.max_players.unwrap_or_default(),
                job_id: r.id.filter(|id| is_uuid(id)),
                access_code: r.access_code.filter(|code| is_uuid(code)),
            })
        }).collect();
        if servers.len() < total || bad_job + bad_code > 0 {
            log::debug!(
                "private_servers: place {place_id}: {} of {total} row(s) without vipServerId, {bad_job} job id(s) and {bad_code} access code(s) not GUIDs",
                total - servers.len()
            );
        }
        Ok(PrivateServerPage {
            servers,
            next_cursor: list.next_page_cursor.filter(|c| !c.is_empty()),
            join_restricted: list.game_join_restricted.unwrap_or_default(),
        })
    }

    pub async fn transactions(&self, account_id: i64, cookie: &Secret, user_id: i64, kind: RobuxKind) -> Result<Vec<RobuxTransaction>> {
        let route = endpoints::TRANSACTIONS;
        let url = endpoints::fill(route, user_id) + kind.path();
        let page: types::TransactionPage = self.get(route, &url, account_id, Some(cookie)).await?;
        let row = |t: types::TransactionRow| {
            let details = t.details.unwrap_or_default();
            RobuxTransaction {
                created: t.created,
                amount: t.currency.and_then(|c| c.amount).unwrap_or(0.0).round() as i64,
                what: details.name.or(details.place.and_then(|p| p.name)).unwrap_or_default(),
                who: t.agent.and_then(|a| a.name).unwrap_or_default(),
                pending: t.is_pending.unwrap_or(false),
            }
        };
        Ok(page.data.unwrap_or_default().into_iter().map(row).collect())
    }

    pub async fn transaction_totals(&self, account_id: i64, cookie: &Secret, user_id: i64) -> Result<RobuxTotals> {
        let route = endpoints::TRANSACTION_TOTALS;
        let t: types::TransactionTotals = self.get(route, &endpoints::fill(route, user_id), account_id, Some(cookie)).await?;
        let whole = |v: Option<f64>| v.map(|v| v.round() as i64);
        Ok(RobuxTotals { incoming: whole(t.incoming_robux_total), outgoing: whole(t.outgoing_robux_total), pending: whole(t.pending_robux_total) })
    }

    pub async fn client_version(&self) -> Result<String> {
        Ok(self.client_version_and_upload().await?.0)
    }

    pub async fn client_version_and_upload(&self) -> Result<(String, String)> {
        let route = endpoints::CLIENT_VERSION;
        let (_, body, _) = self.request(Method::GET, route, route, None, 0, None).await?;
        Ok((client_version_of(&body)?, version_field(&body, "clientVersionUpload", crate::launcher::update::is_version)?))
    }

    /// Roblox puts some PCs on a test channel.
    pub async fn client_version_on(&self, channel: &str) -> Result<String> {
        let url = format!("{}/channel/{channel}", endpoints::CLIENT_VERSION);
        let (_, body, _) = self.request(Method::GET, endpoints::CLIENT_VERSION, &url, None, 0, None).await?;
        client_version_of(&body)
    }

    pub async fn download(&self, url: &str, max: u64, mut progress: impl FnMut(u64, Option<u64>)) -> Result<Vec<u8>> {
        let http = self.http.as_ref().map_err(|e| AppError::Internal(tr!("HTTP client unavailable: {why}", why = e)))?;
        let (url, _) = self.target(url)?;
        crate::http::note(url.as_str(), Feature::Roblox);
        let mut resp = http.get(url).timeout(Duration::from_secs(300)).send().await.map_err(network)?;
        if !resp.status().is_success() {
            log::warn!("download: HTTP {}", resp.status().as_u16());
            return Err(AppError::Roblox(format!("download: HTTP {}", resp.status().as_u16())));
        }
        let too_big = || {
            log::warn!("download: over {max} bytes, refused");
            AppError::Roblox(format!("download over {} MB", max / 1_000_000))
        };
        let total = resp.content_length();
        if total.is_some_and(|t| t > max) {
            return Err(too_big());
        }
        let mut out = Vec::with_capacity(total.unwrap_or(0) as usize);
        while let Some(chunk) = resp.chunk().await.map_err(network)? {
            if (out.len() + chunk.len()) as u64 > max {
                return Err(too_big());
            }
            out.extend_from_slice(&chunk);
            progress(out.len() as u64, total);
        }
        Ok(out)
    }

    async fn request(
        &self,
        method: Method,
        route: &'static str,
        url: &str,
        body: Option<&Value>,
        account_id: i64,
        cookie: Option<&Secret>,
    ) -> Result<Reply> {
        let account_id = if cookie.is_some() { account_id } else { 0 };
        let http = self.http.as_ref().map_err(|e| AppError::Internal(tr!("HTTP client unavailable: {why}", why = e)))?;
        let (url, web) = self.target(url)?;
        let (mut rotated, mut csrf_retried, mut attempts) = (None::<Secret>, false, 0);
        loop {
            self.wait_turn(route).await?;
            let current = rotated.as_ref().or(cookie);
            let mut req = http.request(method.clone(), url.clone());
            if let Some(current) = current {
                req = req.header(COOKIE, cookie_header(current)?);
            }
            if web {
                req = req.header(REFERER, endpoints::WWW).header(ORIGIN, endpoints::WEB_ORIGIN);
            }
            let token = lock(&self.csrf).get(&account_id).cloned();
            if (method != Method::GET || csrf_retried)
                && let Some(token) = token
            {
                req = req.header(CSRF, token);
            }
            if let Some(body) = body {
                req = req.json(body);
            }

            crate::http::note(url.as_str(), Feature::Roblox);
            let mut resp = req.send().await.map_err(network)?;
            let (status, headers) = (resp.status(), resp.headers().clone());
            let limits = RateLimit::parse(&headers);
            if let (Some(remaining), Some(reset)) = (limits.remaining, limits.reset_secs()) {
                self.set_window(route, remaining, reset);
            }
            if let Some(current) = current
                && let Some(new) = rotated_cookie(&headers).filter(|new| new.expose() != current.expose())
            {
                if account_id != 0 {
                    log::debug!("account {account_id}: cookie rotated by Roblox");
                    (self.on_rotate)(account_id, new.clone());
                }
                rotated = Some(new);
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = resp.chunk().await.map_err(network)? {
                if bytes.len() + chunk.len() > MAX_BODY {
                    return Err(AppError::Roblox(tr!("Roblox's answer was too large.")));
                }
                bytes.extend_from_slice(&chunk);
            }

            if status.is_success() {
                return Ok((headers, bytes, rotated));
            }
            if status == StatusCode::TOO_MANY_REQUESTS {
                attempts += 1;
                let wait = limits.reset.or(limits.retry_after).unwrap_or(1 << (attempts - 1)).max(1);
                self.set_window(route, 0, wait);
                if attempts >= MAX_ATTEMPTS || wait > MAX_WAIT_SECS {
                    log::warn!("rate limited on {route} {attempts} times, giving up");
                    return Err(AppError::RateLimited(wait));
                }
                log::info!("rate limited on {route}, retrying in {wait} s");
                continue;
            }
            if status == StatusCode::FORBIDDEN
                && !csrf_retried
                && !headers.contains_key(CHALLENGE)
                && let Some(token) = headers.get(CSRF).and_then(|v| v.to_str().ok())
            {
                lock(&self.csrf).insert(account_id, token.to_owned());
                csrf_retried = true;
                continue;
            }
            // The server list's "Guest users are not allowed." (Recommended / BestLatency).
            if route == endpoints::SERVERS_PUBLIC && status == StatusCode::BAD_REQUEST && error_code(&bytes) == Some((7, 0)) {
                return Err(AppError::Invalid(tr!(
                    "Pick an account to sort by Recommended or Best latency: Roblox only does that for a signed-in account."
                )));
            }
            let e = classify(status, &headers, &bytes);
            log::warn!("{route}: HTTP {status}, code {:?}: {e}", error_code(&bytes));
            if status == StatusCode::FORBIDDEN {
                let header = |name| headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or("-");
                log::warn!(
                    "{route}: 403 details: CSRF retried {csrf_retried}, x-csrf-token sent back {}, challenge {}, challenge type {}, message {:?}, content-type {}, server {}",
                    headers.contains_key(CSRF),
                    headers.contains_key(CHALLENGE),
                    header(CHALLENGE_TYPE),
                    error_message(&bytes),
                    header("content-type"),
                    header("server"),
                );
            }
            return Err(e);
        }
    }

    fn target(&self, url: &str) -> Result<(Url, bool)> {
        let bad = |e: url::ParseError| {
            log::error!("bad Roblox URL: {e}");
            AppError::Internal("bad Roblox URL".into())
        };
        let mut u = Url::parse(url).map_err(bad)?;
        let web = matches!(u.host_str(), Some("auth.roblox.com" | "apis.roblox.com" | "gamejoin.roblox.com"));
        if let Some(base) = &self.base {
            u = Url::parse(&format!("{base}{}", &u[url::Position::BeforePath..])).map_err(bad)?;
        }
        Ok((u, web))
    }

    async fn wait_turn(&self, route: &'static str) -> Result<()> {
        loop {
            let wait = {
                let mut windows = lock(&self.windows);
                let now = Instant::now();
                match windows.get_mut(route) {
                    Some(w) if now < w.reset_at && w.remaining == 0 => w.reset_at - now,
                    Some(w) if now < w.reset_at => {
                        w.remaining -= 1;
                        return Ok(());
                    }
                    _ => return Ok(()),
                }
            };
            if wait.as_secs() > MAX_WAIT_SECS {
                return Err(AppError::RateLimited(wait.as_secs()));
            }
            tokio::time::sleep(wait).await;
        }
    }

    fn set_window(&self, route: &'static str, remaining: u64, reset_secs: u64) {
        // The longest real window is an hour.
        let reset_at = Instant::now() + Duration::from_secs(reset_secs.min(3600));
        lock(&self.windows).insert(route, Window { remaining, reset_at });
    }
}

const MAX_WAIT_SECS: u64 = 60;
const MAX_BODY: usize = 16 << 20;
const COOKIE_MARK: &str = "_|WARNING:-DO-NOT-SHARE-THIS.";

#[derive(Debug, Default, PartialEq)]
struct RateLimit {
    /// Window length in seconds, the `w=` of `x-ratelimit-limit: 20, 20;w=60`.
    window: Option<u64>,
    remaining: Option<u64>,
    reset: Option<u64>,
    retry_after: Option<u64>,
}

impl RateLimit {
    fn parse(h: &HeaderMap) -> RateLimit {
        let get = |name: &str| h.get(name).and_then(|v| v.to_str().ok());
        RateLimit {
            window: get("x-ratelimit-limit").and_then(|v| v.split_once("w=")).and_then(|(_, w)| first_number(w)),
            remaining: get("x-ratelimit-remaining").and_then(first_number),
            reset: get("x-ratelimit-reset").and_then(first_number),
            retry_after: get(RETRY_AFTER.as_str()).and_then(first_number),
        }
    }

    /// Roblox aligns windows to the clock.
    fn reset_secs(&self) -> Option<u64> {
        self.reset.or_else(|| {
            let w = self.window.filter(|&w| w > 0)?;
            let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
            Some(w - now % w)
        })
    }
}

fn first_number(v: &str) -> Option<u64> {
    v.split([',', ';']).next()?.trim().parse().ok()
}

/// Deletions (empty value, `Max-Age=0`, a 1970 expiry) are not a rotation.
fn rotated_cookie(h: &HeaderMap) -> Option<Secret> {
    let parse = |v: &str| {
        let mut parts = v.split(';');
        let value = parts.next()?.trim().strip_prefix(".ROBLOSECURITY=")?.trim();
        let deleted = !value.starts_with(COOKIE_MARK)
            || value.len() > 8192
            || !value.bytes().all(|b| b.is_ascii_graphic())
            || parts.any(|a| {
                let a = a.trim().to_ascii_lowercase();
                a == "max-age=0" || a.starts_with("max-age=-") || (a.starts_with("expires=") && a.contains("1970"))
            });
        (!deleted).then(|| Secret::new(value))
    };
    h.get_all(SET_COOKIE).iter().filter_map(|v| v.to_str().ok()).filter_map(parse).next_back()
}

fn cookie_header(cookie: &Secret) -> Result<HeaderValue> {
    let raw = Zeroizing::new(format!(".ROBLOSECURITY={}", cookie.expose()));
    let mut v = HeaderValue::from_str(&raw).map_err(|_| {
        log::warn!("cookie has bytes not allowed in a header");
        AppError::CookieInvalid
    })?;
    v.set_sensitive(true);
    Ok(v)
}

fn classify(status: StatusCode, headers: &HeaderMap, body: &[u8]) -> AppError {
    match status {
        StatusCode::UNAUTHORIZED if error_code(body) == Some((9002, 2)) => AppError::BoundSessionRequired,
        StatusCode::UNAUTHORIZED => AppError::CookieInvalid,
        StatusCode::FORBIDDEN if headers.contains_key(CHALLENGE) || error_message(body).is_some_and(|m| m == MODERATED) => AppError::Challenge,
        s => AppError::Roblox(format!("HTTP {}", s.as_u16())),
    }
}

/// Roblox errors come as `{errors:[{..}]}` or a flat `{code, ..}`; bare strings, `{Error: ..}` and empty bodies have no code.
fn error_code(body: &[u8]) -> Option<(i64, i64)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let e = v.get("errors").and_then(|e| e.get(0)).unwrap_or(&v);
    Some((e.get("code")?.as_i64()?, e.get("subcode").and_then(Value::as_i64).unwrap_or(0)))
}

fn error_message(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let e = v.get("errors").and_then(|e| e.get(0)).unwrap_or(&v);
    Some(e.get("message")?.as_str()?.to_owned())
}

fn network(e: reqwest::Error) -> AppError {
    let what = if e.is_timeout() {
        tr!("timed out")
    } else if e.is_connect() {
        tr!("could not connect")
    } else {
        tr!("connection failed")
    };
    let host = e.url().and_then(Url::host_str).map(str::to_owned);
    let e = e.without_url();
    let mut why = e.to_string();
    let mut src = std::error::Error::source(&e);
    while let Some(s) = src {
        why.push_str(&format!(": {s}"));
        src = s.source();
    }
    log::warn!("Roblox request to {} failed: {why}", host.as_deref().unwrap_or("?"));
    match host {
        Some(host) => AppError::Network(format!("{what} ({host})")),
        None => AppError::Network(what),
    }
}

fn client_version_of(body: &[u8]) -> Result<String> {
    let name = if cfg!(target_os = "macos") { "version" } else { "clientVersionUpload" };
    version_field(body, name, crate::launcher::update::is_live_version)
}

fn version_field(body: &[u8], name: &str, valid: fn(&str) -> bool) -> Result<String> {
    let v: String = field(json(body)?, name)?;
    if valid(&v) {
        Ok(v)
    } else {
        log::debug!("client version: unexpected {name} {:?}", v.chars().take(64).collect::<String>());
        Err(unreadable())
    }
}

fn json<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| {
        log::warn!("unreadable Roblox answer: {:?} error at line {} column {}", e.classify(), e.line(), e.column());
        unreadable()
    })
}

fn field<T: DeserializeOwned>(mut v: Value, name: &str) -> Result<T> {
    serde_json::from_value(v.get_mut(name).map(Value::take).unwrap_or_default()).map_err(|e| {
        log::warn!("unreadable Roblox answer: field \"{name}\" is missing or {:?}", e.classify());
        unreadable()
    })
}

fn unreadable() -> AppError {
    AppError::Roblox("unreadable response".into())
}

/// Roblox fails a whole presence batch on one id ≤ 0.
fn valid_ids(ids: &[i64]) -> Vec<i64> {
    let mut ids: Vec<i64> = ids.iter().copied().filter(|&id| id > 0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

fn csv(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

fn with_cursor(mut url: String, cursor: Option<String>) -> String {
    if let Some(c) = cursor {
        url.push_str("&cursor=");
        url.push_str(&crate::launcher::uri::encode(&c));
    }
    url
}

async fn paged<T, F, Fut>(what: &str, max: usize, gap: Duration, mut page: F) -> Result<Listed<T>>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: std::future::Future<Output = Result<(Vec<T>, Option<String>)>>,
{
    let mut out = Listed { items: Vec::new(), more: false, complete: true };
    let mut cursor = None;
    for n in 0..max {
        if n > 0 && !gap.is_zero() {
            tokio::time::sleep(gap).await;
        }
        match page(cursor.take()).await {
            Ok((rows, next)) => {
                out.items.extend(rows);
                match next.filter(|c| !c.is_empty()) {
                    Some(c) => cursor = Some(c),
                    None => return Ok(out),
                }
            }
            Err(e) if n == 0 => return Err(e),
            Err(e) => {
                log::info!("{what}: page {} failed, keeping the {} read: {e}", n + 1, out.items.len());
                out.more = true;
                out.complete = false;
                return Ok(out);
            }
        }
    }
    log::info!("{what}: stopped at {max} pages");
    out.more = true;
    Ok(out)
}

fn banner_of(rows: Data<types::BannerRow>, universe_id: i64) -> Option<String> {
    let row = rows.data.into_iter().find(|r| r.universe_id == universe_id)?;
    row.thumbnails.into_iter().find(|t| t.state == "Completed")?.image_url.filter(|u| is_rbxcdn(u))
}

fn sort_thumbnails(page: Thumbnails, out: &mut HashMap<i64, String>) -> Vec<i64> {
    let mut pending = Vec::new();
    for t in page.data {
        match (t.state.as_str(), t.image_url) {
            ("Completed", Some(url)) if is_rbxcdn(&url) => {
                out.insert(t.target_id, url);
            }
            ("Pending", _) => pending.push(t.target_id),
            (state, _) => log::debug!("thumbnail for {} dropped ({:?})", t.target_id, state.chars().take(64).collect::<String>()),
        }
    }
    pending
}

fn popular_of(page: types::ExploreSorts) -> Vec<crate::model::GameSort> {
    page.sorts
        .into_iter()
        .filter(|s| s.content_type == "Games" && !s.sort_id.is_empty())
        .map(|s| crate::model::GameSort {
            id: s.sort_id,
            name: s.sort_display_name,
            games: s
                .games
                .into_iter()
                .filter(|g| !g.is_sponsored)
                .filter_map(|g| {
                    Some(crate::model::PopularGame {
                        universe_id: g.universe_id.filter(|&id| id > 0)?,
                        root_place_id: g.root_place_id.filter(|&id| id > 0)?,
                        name: g.name,
                        playing: g.player_count,
                        up_votes: g.total_up_votes,
                        down_votes: g.total_down_votes,
                        icon_url: None,
                    })
                })
                .collect(),
        })
        .filter(|s| !s.games.is_empty())
        .collect()
}

const SEARCH_GAMES: usize = 8;
const SEARCH_PLAYERS: usize = 3;

fn search_of(v: Value) -> (Vec<crate::model::PopularGame>, Vec<crate::model::UserRef>) {
    let page: types::OmniSearch = serde_json::from_value(v).unwrap_or_default();
    let mut games = Vec::new();
    let mut players = Vec::new();
    for group in page.search_results {
        let rows = group.contents.into_iter();
        match group.content_group_type.as_str() {
            "Game" => games.extend(rows.filter_map(|c| serde_json::from_value::<types::ExploreGame>(c).ok()).filter(|g| !g.is_sponsored).filter_map(|g| {
                Some(crate::model::PopularGame {
                    universe_id: g.universe_id.filter(|&id| id > 0)?,
                    root_place_id: g.root_place_id.filter(|&id| id > 0)?,
                    name: g.name,
                    playing: g.player_count,
                    up_votes: g.total_up_votes,
                    down_votes: g.total_down_votes,
                    icon_url: None,
                })
            })),
            "User" => players.extend(rows.filter_map(|c| serde_json::from_value::<types::OmniUser>(c).ok()).filter_map(|u| {
                Some(crate::model::UserRef { user_id: u.content_id.filter(|&id| id > 0)?, username: Some(u.username).filter(|n| !n.is_empty())?, display_name: u.display_name })
            })),
            _ => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    games.retain(|g| seen.insert(g.universe_id));
    games.truncate(SEARCH_GAMES);
    players.truncate(SEARCH_PLAYERS);
    (games, players)
}

/// Roblox answers a hidden inventory with 403 and no challenge.
pub fn is_private_inventory(e: &AppError) -> bool {
    matches!(e, AppError::Roblox(m) if m == "HTTP 403")
}

fn is_rbxcdn(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".rbxcdn.com")))
}

fn enabled_methods(config: TwoStepConfig) -> Vec<String> {
    let name = |v: &Value| match v {
        Value::Number(n) => MEDIA_TYPES.get(usize::try_from(n.as_u64()?).ok()?).copied(),
        Value::String(s) => MEDIA_TYPES.iter().find(|m| m.eq_ignore_ascii_case(s)).copied(),
        _ => None,
    };
    config
        .methods
        .iter()
        .filter(|m| m.enabled)
        .filter_map(|m| {
            let n = name(&m.media_type);
            if n.is_none() {
                log::debug!("2-step: unknown mediaType {:?}", m.media_type.to_string().chars().take(64).collect::<String>());
            }
            n
        })
        .filter(|n| !matches!(*n, "RecoveryCode" | "Password"))
        .map(String::from)
        .collect()
}

/// A ban that has ended still needs a click on roblox.com, so it counts as Warned.
pub fn standing_of(v: &Value, now: i64) -> (Standing, Option<i64>) {
    let words = ["punishmentTypeDescription", "punishmentType"].iter().find_map(|k| match &v[k] {
        Value::Null => None,
        Value::String(s) => Some(s.trim().to_lowercase()).filter(|s| !s.is_empty()),
        other => Some(other.to_string()),
    });
    let Some(words) = words else { return (Standing::Good, None) };
    let until = v["endDate"].as_str().and_then(rfc3339_ms);
    if words.starts_with("warn") || words.starts_with("reminder") || until.is_some_and(|u| u <= now) {
        (Standing::Warned, None)
    } else {
        (Standing::Banned, until)
    }
}

fn rfc3339_ms(s: &str) -> Option<i64> {
    let d = time::OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).ok()?;
    i64::try_from(d.unix_timestamp_nanos() / 1_000_000).ok()
}

