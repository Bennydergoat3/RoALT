use serde::{Deserialize, Serialize};

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticatedUser {
    pub id: i64,
    pub name: String,
    pub display_name: String,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserDetails {
    pub id: i64,
    pub name: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    pub created: Option<String>,
    #[serde(default)]
    pub is_banned: bool,
    #[serde(default)]
    pub has_verified_badge: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocialCounts {
    pub friends: i64,
    pub followers: i64,
    pub following: i64,
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UserPresence {
    pub user_id: i64,
    pub user_presence_type: i64,
    pub last_location: Option<String>,
    pub place_id: Option<i64>,
    pub root_place_id: Option<i64>,
    pub game_id: Option<String>,
    pub universe_id: Option<i64>,
}

#[derive(Deserialize, Debug)]
pub struct Data<T> {
    pub data: Vec<T>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: Option<i64>,
    pub root_place_id: Option<i64>,
    pub name: Option<String>,
    pub creator: Option<Party>,
    pub playing: Option<i64>,
    pub visits: Option<i64>,
    pub max_players: Option<i32>,
    pub create_vip_servers_allowed: Option<bool>,
    pub favorited_count: Option<i64>,
    pub created: Option<String>,
    pub updated: Option<String>,
    /// The old single genre ("All" for most); `genre_l1` replaces it.
    pub genre: Option<String>,
    #[serde(rename = "genre_l1")]
    pub genre_l1: Option<String>,
    #[serde(rename = "genre_l2")]
    pub genre_l2: Option<String>,
    /// "MorphToR6", "MorphToR15" or "PlayerChoice"; an int has been seen too (then not shown).
    pub universe_avatar_type: Option<serde_json::Value>,
    pub copying_allowed: Option<bool>,
}

#[derive(Deserialize, Debug)]
pub struct Party {
    pub id: Option<i64>,
    pub name: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    #[serde(rename = "hasVerifiedBadge", default)]
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GameDetails {
    pub universe_id: i64,
    pub root_place_id: i64,
    pub name: String,
    pub creator: String,
    pub creator_verified: bool,
    pub playing: i64,
    pub visits: i64,
    pub max_players: i32,
    pub private_servers: bool,
    pub favourites: i64,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub genre: Option<String>,
    pub subgenre: Option<String>,
    pub group_id: Option<i64>,
    pub avatar_type: Option<String>,
    pub copying: Option<bool>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AgeRecommendation {
    pub age_recommendation_details: Option<AgeDetails>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AgeDetails {
    pub summary: Option<AgeSummary>,
    pub descriptor_usages: Vec<DescriptorUsage>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AgeSummary {
    pub age_recommendation: Option<AgeLabel>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AgeLabel {
    pub display_name: Option<String>,
    pub minimum_age: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DescriptorUsage {
    pub descriptor: Option<Descriptor>,
    pub contains: Option<bool>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Descriptor {
    pub display_name: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UniverseRow {
    pub is_archived: Option<bool>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct IdPage {
    pub next_page_cursor: Option<String>,
    pub data: Option<Vec<IdRow>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct IdRow {
    pub id: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GroupRow {
    pub member_count: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct GroupRoleRow {
    pub group: Option<GroupInfo>,
    pub role: Option<RoleInfo>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GroupInfo {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub member_count: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct RoleInfo {
    pub id: Option<i64>,
    pub name: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RobloxBadgeRow {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub image_url: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UserGamePage {
    pub next_page_cursor: Option<String>,
    pub data: Option<Vec<UserGameRow>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UserGameRow {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub root_place: Option<IdRow>,
    pub place_visits: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct VoteRow {
    pub id: Option<i64>,
    pub up_votes: Option<i64>,
    pub down_votes: Option<i64>,
}

/// An empty `nextPageToken` is the end.
#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PassPage {
    pub game_passes: Option<Vec<PassRow>>,
    pub next_page_token: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PassRow {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub display_name: Option<String>,
    pub is_for_sale: Option<bool>,
    /// Null when off sale.
    pub price: Option<i64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BadgePage {
    pub next_page_cursor: Option<String>,
    pub data: Option<Vec<BadgeRow>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BadgeRow {
    pub id: Option<i64>,
    pub name: Option<String>,
    pub display_name: Option<String>,
    pub enabled: Option<bool>,
    pub statistics: Option<BadgeStats>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BadgeStats {
    pub past_day_awarded_count: Option<i64>,
    pub awarded_count: Option<i64>,
    /// A fraction (0.001 is 0.1 %), despite the name.
    pub win_rate_percentage: Option<f64>,
}

/// One row per copy.
#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectiblePage {
    pub next_page_cursor: Option<String>,
    pub data: Option<Vec<CollectibleRow>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectibleRow {
    pub asset_id: Option<i64>,
    pub name: Option<String>,
    pub recent_average_price: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Listed<T> {
    pub items: Vec<T>,
    pub more: bool,
    pub complete: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Holding {
    pub asset_id: i64,
    pub name: String,
    pub copies: u32,
    pub rap: i64,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExploreSorts {
    pub sorts: Vec<ExploreSort>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExploreSort {
    pub content_type: String,
    pub sort_id: String,
    pub sort_display_name: String,
    pub games: Vec<ExploreGame>,
}

/// Undocumented shape.
#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OmniSearch {
    pub search_results: Vec<OmniGroup>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OmniGroup {
    pub content_group_type: String,
    pub contents: Vec<serde_json::Value>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct OmniUser {
    pub content_id: Option<i64>,
    pub username: String,
    pub display_name: String,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ExploreGame {
    pub universe_id: Option<i64>,
    pub root_place_id: Option<i64>,
    pub name: String,
    pub player_count: i64,
    pub total_up_votes: i64,
    pub total_down_votes: i64,
    pub is_sponsored: bool,
}

#[derive(Deserialize, Debug)]
pub struct Thumbnails {
    pub data: Vec<Thumbnail>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Thumbnail {
    pub target_id: i64,
    pub state: String,
    /// `""` while Pending; Blocked may carry a placeholder.
    pub image_url: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BannerRow {
    pub universe_id: i64,
    #[serde(default)]
    pub thumbnails: Vec<BannerThumb>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BannerThumb {
    pub state: String,
    pub image_url: Option<String>,
}

/// Roblox silently drops fields it doesn't know, row by row.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profiles {
    #[serde(default)]
    pub profile_details: Vec<Profile>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub user_id: i64,
    pub has_roblox_subscription: Option<bool>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Presences {
    pub user_presences: Vec<UserPresence>,
}

#[derive(Deserialize, Debug)]
pub struct TwoStepConfig {
    #[serde(default)]
    pub methods: Vec<TwoStepMethod>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct TwoStepMethod {
    /// An enum int (0 Email … 7 Passkey) or its name.
    pub media_type: serde_json::Value,
    #[serde(default)]
    pub enabled: bool,
}

/// Roblox omits fields freely.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShareLinkResolution {
    pub private_server_invite_data: Option<ShareTarget>,
    pub experience_invite_data: Option<ShareTarget>,
    pub notification_experience_invite_data: Option<ShareTarget>,
    pub screenshot_invite_data: Option<ShareTarget>,
    pub experience_details_invite_data: Option<ShareTarget>,
    pub experience_affiliate_data: Option<ShareTarget>,
    pub experience_event_data: Option<ShareTarget>,
    pub profile_link_resolution_response_data: Option<ShareTarget>,
}

#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShareTarget {
    pub status: Option<String>,
    pub place_id: Option<i64>,
    pub universe_id: Option<i64>,
    pub link_code: Option<String>,
    pub instance_id: Option<String>,
    pub launch_data: Option<String>,
    pub user_id: Option<i64>,
    /// ExperienceAffiliate / ExperienceEvent keep launch data here.
    pub join_data: Option<serde_json::Value>,
}

#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ShareLinkV2 {
    pub link_type: Option<String>,
    pub status: Option<String>,
    pub target_id: Option<i64>,
    pub custom_data: Option<serde_json::Value>,
}

/// `status` is an int (0-3) in the spec but strings have been seen.
#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct FriendStatusRow {
    pub id: i64,
    #[serde(default)]
    pub status: serde_json::Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FriendStatus {
    NotFriends,
    Friends,
    RequestSent,
    RequestReceived,
}

impl FriendStatus {
    pub fn of(v: &serde_json::Value) -> FriendStatus {
        let n = match v {
            serde_json::Value::Number(n) => n.as_i64(),
            serde_json::Value::String(s) => ["NotFriends", "Friends", "RequestSent", "RequestReceived"]
                .iter()
                .position(|x| x.eq_ignore_ascii_case(s))
                .map(|i| i as i64),
            _ => None,
        };
        match n {
            Some(1) => FriendStatus::Friends,
            Some(2) => FriendStatus::RequestSent,
            Some(3) => FriendStatus::RequestReceived,
            _ => FriendStatus::NotFriends,
        }
    }
}

#[derive(Deserialize, Debug, Clone, PartialEq)]
pub struct FriendOnline {
    pub id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default, rename = "displayName")]
    pub display_name: String,
    #[serde(rename = "userPresence")]
    pub presence: Option<FriendPresence>,
}

#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(rename_all = "PascalCase")]
pub struct FriendPresence {
    pub user_presence_type: Option<String>,
    #[serde(rename = "lastLocation")]
    pub last_location: Option<String>,
    #[serde(rename = "placeId")]
    pub place_id: Option<i64>,
    #[serde(rename = "rootPlaceId")]
    pub root_place_id: Option<i64>,
    #[serde(rename = "gameInstanceId")]
    pub game_instance_id: Option<String>,
    #[serde(rename = "universeId")]
    pub universe_id: Option<i64>,
}

/// `data` may be null.
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerList {
    pub data: Option<Vec<ServerRow>>,
    pub next_page_cursor: Option<String>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerRow {
    pub id: Option<String>,
    pub max_players: Option<i32>,
    pub playing: Option<i32>,
    pub fps: Option<f64>,
    pub ping: Option<i64>,
    pub friend_count: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateServerList {
    pub data: Option<Vec<PrivateServerRow>>,
    pub next_page_cursor: Option<String>,
    pub game_join_restricted: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivateServerRow {
    pub vip_server_id: Option<i64>,
    pub name: Option<String>,
    pub owner: Option<Party>,
    pub playing: Option<i32>,
    pub max_players: Option<i32>,
    pub id: Option<String>,
    pub access_code: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TransactionPage {
    pub data: Option<Vec<TransactionRow>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TransactionRow {
    pub created: Option<String>,
    pub is_pending: Option<bool>,
    pub agent: Option<Named>,
    pub details: Option<TransactionDetails>,
    pub currency: Option<TransactionCurrency>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Named {
    pub name: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct TransactionDetails {
    pub name: Option<String>,
    pub place: Option<Named>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct TransactionCurrency {
    pub amount: Option<f64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TransactionTotals {
    pub incoming_robux_total: Option<f64>,
    pub outgoing_robux_total: Option<f64>,
    pub pending_robux_total: Option<f64>,
}
