pub const USERS_AUTHENTICATED: &str = "https://users.roblox.com/v1/users/authenticated";
pub const LOGIN_PAGE: &str = "https://www.roblox.com/login";
pub const WWW: &str = "https://www.roblox.com/";
/// `Origin` the website sends to auth.roblox.com and apis.roblox.com (`Referer` is `WWW`).
pub const WEB_ORIGIN: &str = "https://www.roblox.com";

pub const USER: &str = "https://users.roblox.com/v1/users/{}";
pub const HEADSHOTS: &str =
    "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={}&size=150x150&format=Png&isCircular=false";
pub const CURRENCY: &str = "https://economy.roblox.com/v1/user/currency";
pub const PREMIUM: &str = "https://premiumfeatures.roblox.com/v1/users/{}/validate-membership";
pub const PROFILES: &str = "https://apis.roblox.com/user-profile-api/v1/user/profiles/get-profiles";
pub const FRIENDS_COUNT: &str = "https://friends.roblox.com/v1/users/{}/friends/count";
pub const FOLLOWERS_COUNT: &str = "https://friends.roblox.com/v1/users/{}/followers/count";
pub const FOLLOWINGS_COUNT: &str = "https://friends.roblox.com/v1/users/{}/followings/count";
pub const PRESENCE: &str = "https://presence.roblox.com/v1/presence/users";
pub const EMAIL: &str = "https://accountsettings.roblox.com/v1/email";
pub const TWO_STEP: &str = "https://twostepverification.roblox.com/v1/users/{}/configuration";
pub const PIN: &str = "https://auth.roblox.com/v1/account/pin";
pub const PHONE: &str = "https://accountinformation.roblox.com/v1/phone";
pub const AGE_VERIFIED_ON: bool = cfg!(test);
pub const AGE_VERIFIED: &str = "https://apis.roblox.com/age-verification-service/v1/age-verification/verified-age";
/// Undocumented; answers `{}` for an account in good standing.
pub const NOT_APPROVED: &str = "https://usermoderation.roblox.com/v1/not-approved";

// Trailing slashes as the website sends them.
pub const CLIENT_ASSERTION: &str = "https://auth.roblox.com/v1/client-assertion/";
pub const AUTH_TICKET: &str = "https://auth.roblox.com/v1/authentication-ticket/";
pub const SESSION_REFRESH: &str = "https://auth.roblox.com/v1/session/refresh";
pub const LOGOUT_OTHERS: &str = "https://auth.roblox.com/v2/logoutfromallsessionsandreauthenticate";
pub const SHARE_LINK: &str = "https://apis.roblox.com/sharelinks/v1/resolve-link";
pub const SHARE_LINK_V2: &str = "https://apis.roblox.com/deeplinks/v2/resolve";
pub const GAMES: &str = "https://games.roblox.com/v1/games?universeIds={}";
pub const USERS_BY_NAME: &str = "https://users.roblox.com/v1/usernames/users";
pub const FRIENDS_ONLINE: &str = "https://friends.roblox.com/v1/users/{}/friends/online";
pub const JOIN_GAME: &str = "https://gamejoin.roblox.com/v1/join-game";

// The two POSTs are no longer in the public spec but are what the website calls.
pub const FRIEND_STATUSES: &str = "https://friends.roblox.com/v1/users/{}/friends/statuses";
pub const REQUEST_FRIENDSHIP: &str = "https://friends.roblox.com/v1/users/{}/request-friendship";
pub const ACCEPT_FRIEND: &str = "https://friends.roblox.com/v1/users/{}/accept-friend-request";

pub const SERVERS_PUBLIC: &str = "https://games.roblox.com/v2/games/{}/servers/Public";
pub const SERVERS_PRIVATE: &str = "https://games.roblox.com/v1/games/{}/private-servers";
pub const PLACE_UNIVERSE: &str = "https://apis.roblox.com/universes/v1/places/{}/universe";
pub const PLACE_ICONS: &str =
    "https://thumbnails.roblox.com/v1/places/gameicons?placeIds={}&returnPolicy=PlaceHolder&size=150x150&format=Png&isCircular=false";

pub const PLACE_ICON_LARGE: &str =
    "https://thumbnails.roblox.com/v1/places/gameicons?placeIds={}&returnPolicy=PlaceHolder&size=512x512&format=Png&isCircular=false";
pub const GAME_BANNERS: &str =
    "https://thumbnails.roblox.com/v1/games/multiget/thumbnails?universeIds={}&countPerUniverse=1&defaults=true&size=768x432&format=Png&isCircular=false";

pub const EXPLORE_SORTS: &str = "https://apis.roblox.com/explore-api/v1/get-sorts?sessionId={}&device=computer";
pub const GAME_ICONS: &str = "https://thumbnails.roblox.com/v1/games/icons?universeIds={}&returnPolicy=PlaceHolder&size=150x150&format=Png&isCircular=false";
/// Undocumented.
pub const OMNI_SEARCH: &str = "https://apis.roblox.com/search-api/omni-search?searchQuery={}&sessionId={}&pageType=all";

// Passes page with `&pageToken=`, badges and collectibles with `&cursor=`. games.roblox.com's own game-passes list is gone (404).
pub const GAME_VOTES: &str = "https://games.roblox.com/v1/games/votes?universeIds={}";
pub const GAME_PASSES: &str = "https://apis.roblox.com/game-passes/v1/universes/{}/game-passes?passView=Full&pageSize=100";
pub const PASS_ICONS: &str = "https://thumbnails.roblox.com/v1/game-passes?gamePassIds={}&size=150x150&format=Png";
pub const GAME_BADGES: &str = "https://badges.roblox.com/v1/universes/{}/badges?limit=100&sortOrder=Asc";
pub const ASSET_THUMBS: &str = "https://thumbnails.roblox.com/v1/assets?assetIds={}&returnPolicy=PlaceHolder&size=110x110&format=Webp&isCircular=false";
pub const BADGE_ICONS: &str = "https://thumbnails.roblox.com/v1/badges/icons?badgeIds={}&size=150x150&format=Png";
/// Needs the account's own cookie: it sees a private inventory, and the limit is per user, not per address.
pub const COLLECTIBLES: &str = "https://inventory.roblox.com/v1/users/{}/assets/collectibles?limit=100&sortOrder=Asc";
/// `GROUP` allows 7 calls a minute: call it only inside the cached `game_stats`.
pub const AGE_RATING: &str = "https://apis.roblox.com/experience-guidelines-api/experience-guidelines/get-age-recommendation";
pub const UNIVERSE: &str = "https://develop.roblox.com/v1/universes/{}";
pub const UNIVERSE_PLACES: &str = "https://develop.roblox.com/v1/universes/{}/places?limit=100";
pub const GROUP: &str = "https://groups.roblox.com/v1/groups/{}";

// Badge list, Premium and username history need a cookie or allow 1 call a minute.
pub const USER_GROUPS: &str = "https://groups.roblox.com/v2/users/{}/groups/roles";
pub const ROBLOX_BADGES: &str = "https://accountinformation.roblox.com/v1/users/{}/roblox-badges";
/// `limit` must be 10, 25 or 50.
pub const USER_GAMES: &str = "https://games.roblox.com/v2/users/{}/games?accessFilter=Public&limit=50&sortOrder=Desc";

// Response shapes unrecorded signed in: read leniently.
pub const TRANSACTIONS: &str = "https://apis.roblox.com/transaction-records/v1/users/{}/transactions?limit=25&itemPricingType=All&transactionType=";
pub const TRANSACTION_TOTALS: &str = "https://apis.roblox.com/transaction-records/v1/users/{}/transaction-totals?timeFrame=Month&transactionType=summary";

pub fn fill(template: &str, value: impl std::fmt::Display) -> String {
    template.replacen("{}", &value.to_string(), 1)
}

#[cfg(windows)]
pub const CLIENT_VERSION: &str = "https://clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer";
#[cfg(target_os = "macos")]
pub const CLIENT_VERSION: &str = "https://clientsettingscdn.roblox.com/v2/client-version/MacPlayer";
#[cfg(target_os = "linux")]
pub const CLIENT_VERSION: &str = "https://clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer";
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub const SETUP: &str = "https://setup.rbxcdn.com/";
