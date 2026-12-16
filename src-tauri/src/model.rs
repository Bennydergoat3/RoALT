use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum VaultMode {
    Dpapi,
    Master,
}

#[derive(Serialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct VaultStatus {
    pub mode: VaultMode,
    pub locked: bool,
    pub needs_master_setup: bool,
    pub accounts: u32,
    pub auto_lock_minutes: u32,
    pub has_recovery: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum AccountStatus {
    Unknown,
    Valid,
    Invalid,
    Challenged,
}

impl AccountStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Valid => "valid",
            Self::Invalid => "invalid",
            Self::Challenged => "challenged",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "valid" => Self::Valid,
            "invalid" => Self::Invalid,
            "challenged" => Self::Challenged,
            "unknown" => Self::Unknown,
            other => {
                log::debug!("unrecognised account status {other:?}");
                Self::Unknown
            }
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Standing {
    #[default]
    Unknown,
    Good,
    Warned,
    Banned,
}

impl Standing {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Good => "good",
            Self::Warned => "warned",
            Self::Banned => "banned",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "good" => Self::Good,
            "warned" => Self::Warned,
            "banned" => Self::Banned,
            _ => Self::Unknown,
        }
    }

    pub fn worsened_from(self, was: Standing) -> bool {
        matches!((was, self), (Self::Good, Self::Warned | Self::Banned) | (Self::Warned, Self::Banned))
    }
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountSummary {
    pub id: i64,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub notes: String,
    pub color: Option<String>,
    pub favourite: bool,
    pub sort_order: i64,
    pub group_ids: Vec<i64>,
    pub status: AccountStatus,
    pub status_checked_at: Option<i64>,
    pub created_at: i64,
    pub allow_disconnect: bool,
    pub launch_args: Option<String>,
    pub discord_muted: bool,
    pub fps_cap: Option<u32>,
    pub full_quality: bool,
    pub main: bool,
    pub custom_flags: BTreeMap<String, String>,
    pub client_limits: Option<ClientPrefs>,
    pub profile: Option<crate::performance::Profile>,
    pub refreshed_at: Option<i64>,
    pub standing: Standing,
    pub standing_until: Option<i64>,
    pub rejoin_same_server: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct ClientPrefs {
    pub limits: Limits,
    pub anti_afk: bool,
}

impl Default for ClientPrefs {
    fn default() -> Self {
        Self { limits: Limits::default(), anti_afk: true }
    }
}

#[derive(Deserialize, TS, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountPatch {
    #[ts(optional)]
    pub alias: Option<String>,
    #[ts(optional)]
    pub notes: Option<String>,
    #[ts(optional)]
    pub color: Option<String>,
    #[ts(optional)]
    pub favourite: Option<bool>,
    #[ts(optional)]
    pub group_ids: Option<Vec<i64>>,
    #[ts(optional)]
    pub allow_disconnect: Option<bool>,
    #[ts(optional)]
    pub rejoin_same_server: Option<bool>,
    #[ts(optional)]
    pub launch_args: Option<String>,
    #[ts(optional)]
    pub discord_muted: Option<bool>,
    #[ts(optional)]
    pub fps_cap: Option<u32>,
    #[ts(optional)]
    pub full_quality: Option<bool>,
    #[ts(optional)]
    pub main: Option<bool>,
    #[ts(optional)]
    pub custom_flags: Option<BTreeMap<String, String>>,
    #[ts(optional)]
    pub clear_client_limits: Option<bool>,
    #[ts(optional)]
    pub profile: Option<crate::performance::Profile>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Group {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
    pub sort_order: i64,
    #[serde(default)]
    pub defaults: GroupDefaults,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct GroupDefaults {
    pub fps_cap: Option<u32>,
    pub full_quality: Option<bool>,
    pub launch_args: Option<String>,
    pub discord_muted: Option<bool>,
    pub allow_disconnect: Option<bool>,
    pub rejoin_same_server: Option<bool>,
    pub client: Option<ClientPrefs>,
}

#[derive(Deserialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GroupInput {
    #[ts(optional)]
    pub id: Option<i64>,
    pub name: String,
    #[ts(optional)]
    pub color: Option<String>,
    #[ts(optional)]
    pub defaults: Option<GroupDefaults>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum WindowLayout {
    #[default]
    Off,
    Fit,
    Tiny,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum WindowTitles {
    #[default]
    Off,
    Alias,
    Username,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum McpAccess {
    #[default]
    Off,
    Read,
    Manage,
    Play,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum TabLayout {
    #[default]
    Top,
    Side,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Theme {
    #[default]
    #[serde(alias = "neon", alias = "bricks")]
    Dark,
    #[serde(alias = "sakura")]
    Light,
    System,
    Custom,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum LookBase {
    #[default]
    Dark,
    Light,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Look {
    pub base: LookBase,
    pub colors: BTreeMap<String, String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum BackgroundMotion {
    #[default]
    Focused,
    Always,
    Never,
}


#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Density {
    #[default]
    Detailed,
    Compact,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Settings {
    pub theme: Theme,
    pub tab_layout: TabLayout,
    pub accent: String,
    pub look: Look,
    pub corners: u8,
    pub background_dim: u8,
    pub background_motion: BackgroundMotion,
    pub density: Density,
    pub auto_lock_minutes: u32,
    pub lock_on_session_lock: bool,
    pub clipboard_clear_seconds: u32,
    pub cache_minutes: u32,
    pub multi_instance: bool,
    pub protect_shared_login: bool,
    pub launch_delay_ms: u32,
    pub auto_rejoin: bool,
    pub auto_restart_on_crash: bool,
    pub stay_awake: bool,
    pub stuck_detect: bool,
    pub breaker_max: u32,
    pub breaker_window_min: u32,
    pub close_grace_s: u32,
    pub launch_args: String,
    pub close_to_tray: bool,
    pub skip_splash: bool,
    pub seasonal: bool,
    pub protect_main: bool,
    pub mute_on_launch: bool,
    pub window_layout: WindowLayout,
    pub window_titles: WindowTitles,
    pub streamer_mode: bool,
    pub layout_monitor: String,
    pub keep_spots: bool,
    pub mem_restart_mb: u32,
    pub mem_throttle: MemThrottle,
    pub mem_pressure_close_pct: u8,
    pub trim_every_min: u32,
    pub auto_spread: bool,
    pub fair_cap: bool,
    pub load_shield: bool,
    pub tuner: TunerSettings,
    pub frame_timing: bool,
    pub gpu: Gpu,
    pub adaptive: Adaptive,
    pub bandwidth_kbps: u32,
    pub anti_afk: AntiAfk,
    pub discord: DiscordEvents,
    pub auto_update: bool,
    pub restart_fleet_for_updates: bool,
    pub ask_browser_links: bool,
    pub self_update: bool,
    pub discord_presence: bool,
    pub discord_rpc: DiscordRpc,
    pub online_count: bool,
    pub restart_every_h: u32,
    pub close_after_h: u32,
    pub news: bool,
    pub show_sponsor: bool,
    pub sign_in_watch: bool,
    pub refresh_sessions: bool,
    pub mcp_access: McpAccess,
    pub rolimons_values: bool,
    pub minimize_on_launch: bool,
    pub panic_hotkey: String,
    pub toggle_hotkey: String,
    pub tile_hotkey: String,
    pub minimize_hotkey: String,
    pub next_client_hotkey: String,
    pub prev_client_hotkey: String,
    pub clean_logs: bool,
    pub fps_cap: u32,
    pub low_graphics: bool,
    pub lighter_rendering: bool,
    pub render_flags: RenderFlags,
    pub custom_flags: BTreeMap<String, String>,
    pub custom_flags_scope: FlagScope,
    pub lock_purchases: bool,
    pub micro_width: u32,
    pub micro_height: u32,
    pub tiny_on_launch: bool,
    pub allow_public_networks: bool,
    pub language: String,
    pub mods_on: bool,
    pub mods_ack: bool,
    pub onboarded: bool,
    pub remote: RemoteSettings,
    pub auto_backup: AutoBackup,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AutoBackup {
    pub every_days: u32,
    pub keep: u32,
    pub folder: String,
}

impl Default for AutoBackup {
    fn default() -> Self {
        Self { every_days: 0, keep: 5, folder: String::new() }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutoBackupLast {
    pub at: i64,
    #[ts(type = "number")]
    pub bytes: u64,
    pub error: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AutoBackupStatus {
    pub last: Option<AutoBackupLast>,
    pub kept: u32,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BackupCounts {
    pub accounts: u32,
    pub groups: u32,
    pub favourites: u32,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConfigCounts {
    pub groups: u32,
    pub favourites: u32,
    pub left_out: u32,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConfigDiff {
    pub new_groups: Vec<String>,
    pub new_favourites: Vec<String>,
    pub skipped_favourites: Vec<String>,
    pub settings_changed: Vec<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct RemoteSettings {
    pub enabled: bool,
    pub pc_name: String,
    pub block_on_public_network: bool,
    #[serde(deserialize_with = "relay_url")]
    pub relay_url: String,
    pub allow_view_previews: bool,
    pub alerts: bool,
}

pub const LEGACY_RELAY_URL: &str = "wss://roalt.dev/ws/remote";

fn relay_url<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    let url = String::deserialize(d)?;
    Ok(if url.trim() == LEGACY_RELAY_URL { RemoteSettings::default().relay_url } else { url })
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            pc_name: String::new(),
            block_on_public_network: false,
            relay_url: "wss://remote.roalt.dev/ws/remote".into(),
            allow_view_previews: true,
            alerts: false,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RemoteRole {
    Control,
    Readonly,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteDevice {
    pub id: String,
    pub label: String,
    pub role: RemoteRole,
    #[ts(type = "number")]
    pub created_at: i64,
    #[ts(type = "number | null")]
    pub last_seen_at: Option<i64>,
    pub connected: bool,
    pub pending: bool,
    pub push: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RemoteState {
    Off,
    Idle,
    Connecting,
    Connected,
    PausedPublic,
    Error,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemotePairPending {
    pub viewer_id: String,
    pub device_id: String,
    pub label: String,
    pub sas: Option<String>,
    pub approved: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemotePairSession {
    pub pair_id: String,
    pub qr_url: String,
    pub manual_code: String,
    #[ts(type = "number")]
    pub expires_at: i64,
    pub pending: Option<RemotePairPending>,
    pub aborted: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RemoteStatus {
    pub state: RemoteState,
    pub pc_id: Option<String>,
    pub pc_name: String,
    pub relay_url: String,
    pub error: Option<String>,
    pub devices: Vec<RemoteDevice>,
    pub active_viewers: u32,
    pub watching: u32,
    pub paused: bool,
    pub pairing: Option<RemotePairSession>,
    pub custom_relay: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NetworkStatus {
    pub public: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct MemThrottle {
    pub mb: u32,
    pub cpu_cap: u8,
}

impl Default for MemThrottle {
    fn default() -> Self {
        Self { mb: 0, cpu_cap: 10 }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TunerMode {
    Off,
    #[default]
    Watch,
    Auto,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TunerAim {
    Strict,
    #[default]
    Balanced,
    Relaxed,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct TunerSettings {
    pub mode: TunerMode,
    pub aim: TunerAim,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Gpu {
    #[default]
    Auto,
    PowerSaving,
    HighPerformance,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GpuAdapter {
    pub name: String,
    pub kind: Gpu,
    #[serde(skip)]
    #[ts(skip)]
    pub luid: u64,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Msaa {
    Default,
    #[default]
    X1,
    X2,
    X4,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum TextureQuality {
    Default,
    #[default]
    Lowest,
    Low,
    Medium,
    High,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RenderMode {
    #[default]
    Default,
    D3d11,
    Vulkan,
    Opengl,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct RenderFlags {
    pub msaa: Msaa,
    pub texture: TextureQuality,
    pub mode: RenderMode,
    pub gray_sky: bool,
    pub no_grass: bool,
    pub lowest_frm: bool,
    pub pause_voxelizer: bool,
}

impl Default for RenderFlags {
    fn default() -> Self {
        Self { msaa: Msaa::X1, texture: TextureQuality::Lowest, mode: RenderMode::Default, gray_sky: false, no_grass: true, lowest_frm: true, pause_voxelizer: false }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FlagScope {
    #[default]
    Global,
    Account,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct AntiAfk {
    pub enabled: bool,
    pub interval_min: u32,
}

impl Default for AntiAfk {
    fn default() -> Self {
        Self { enabled: false, interval_min: 15 }
    }
}


#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DiscordRpc {
    pub show_game: bool,
    pub show_count: bool,
    pub show_elapsed: bool,
    pub show_buttons: bool,
    pub custom_details: String,
    pub custom_state: String,
    pub activity: RpcActivity,
    pub status_text: RpcStatusText,
    pub image: RpcImage,
    pub image_url: String,
    pub image_text: String,
    pub idle_details: String,
    pub idle_state: String,
    pub only_in_game: bool,
    pub button1_label: String,
    pub button1_url: String,
    pub button2_label: String,
    pub button2_url: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RpcActivity {
    #[default]
    Playing,
    Watching,
    Listening,
    Competing,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RpcStatusText {
    #[default]
    App,
    Details,
    State,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum RpcImage {
    #[default]
    Logo,
    Game,
    Custom,
    None,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RpcPreview {
    pub shown: bool,
    pub activity: RpcActivity,
    pub status_text: RpcStatusText,
    pub details: String,
    pub state: Option<String>,
    pub image: Option<String>,
    pub image_text: String,
    pub elapsed: bool,
    pub buttons: Vec<String>,
}

impl Default for DiscordRpc {
    fn default() -> Self {
        Self {
            show_game: true,
            show_count: true,
            show_elapsed: true,
            show_buttons: true,
            custom_details: String::new(),
            custom_state: String::new(),
            activity: RpcActivity::Playing,
            status_text: RpcStatusText::App,
            image: RpcImage::Logo,
            image_url: String::new(),
            image_text: String::new(),
            idle_details: String::new(),
            idle_state: String::new(),
            only_in_game: false,
            button1_label: String::new(),
            button1_url: String::new(),
            button2_label: String::new(),
            button2_url: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PingLevel {
    #[default]
    Urgent,
    Warnings,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct DiscordEvents {
    pub crash: bool,
    pub hang: bool,
    pub mem_restart: bool,
    pub disconnect: bool,
    pub restart: bool,
    pub breaker: bool,
    pub batch_done: bool,
    pub launch: bool,
    pub sign_in: bool,
    pub throttle: bool,
    pub update: bool,
    pub pc: bool,
    pub status_every_min: u32,
    pub ping: String,
    pub ping_level: PingLevel,
    pub report_at: String,
    pub vault: bool,
    pub tuner: bool,
}

impl Default for DiscordEvents {
    fn default() -> Self {
        Self {
            crash: true,
            hang: true,
            mem_restart: true,
            disconnect: true,
            restart: true,
            breaker: true,
            batch_done: true,
            launch: false,
            sign_in: true,
            throttle: false,
            update: true,
            pc: false,
            status_every_min: 0,
            ping: String::new(),
            ping_level: PingLevel::default(),
            report_at: String::new(),
            vault: false,
            tuner: false,
        }
    }
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DiscordStatus {
    pub configured: bool,
    pub webhook: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Adaptive {
    pub enabled: bool,
    pub background: Limits,
}

impl Default for Adaptive {
    fn default() -> Self {
        Self { enabled: false, background: Limits { cpu_cap: Some(25), eco: true, ..Limits::default() } }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            tab_layout: TabLayout::Top,
            accent: String::new(),
            look: Look::default(),
            corners: 100,
            background_dim: 60,
            background_motion: BackgroundMotion::Focused,
            density: Density::Detailed,
            auto_lock_minutes: 15,
            lock_on_session_lock: true,
            clipboard_clear_seconds: 30,
            cache_minutes: 10,
            multi_instance: true,
            protect_shared_login: true,
            launch_delay_ms: 6_000,
            auto_rejoin: false,
            auto_restart_on_crash: false,
            stay_awake: true,
            stuck_detect: false,
            breaker_max: 3,
            breaker_window_min: 10,
            close_grace_s: 5,
            launch_args: String::new(),
            close_to_tray: false,
            skip_splash: false,
            seasonal: true,
            protect_main: true,
            mute_on_launch: false,
            window_layout: WindowLayout::Off,
            window_titles: WindowTitles::Off,
            streamer_mode: false,
            layout_monitor: String::new(),
            keep_spots: false,
            mem_restart_mb: 0,
            mem_throttle: MemThrottle::default(),
            mem_pressure_close_pct: 0,
            trim_every_min: 0,
            auto_spread: false,
            fair_cap: false,
            load_shield: false,
            tuner: TunerSettings::default(),
            frame_timing: true,
            gpu: Gpu::Auto,
            adaptive: Adaptive::default(),
            bandwidth_kbps: 0,
            anti_afk: AntiAfk::default(),
            discord: DiscordEvents::default(),
            auto_update: false,
            restart_fleet_for_updates: false,
            ask_browser_links: false,
            self_update: true,
            discord_presence: true,
            discord_rpc: DiscordRpc::default(),
            online_count: true,
            restart_every_h: 0,
            close_after_h: 0,
            news: true,
            show_sponsor: true,
            sign_in_watch: true,
            refresh_sessions: false,
            mcp_access: McpAccess::Off,
            rolimons_values: false,
            minimize_on_launch: false,
panic_hotkey: String::new(),
toggle_hotkey: String::new(),
tile_hotkey: String::new(),
minimize_hotkey: String::new(),
next_client_hotkey: String::new(),
prev_client_hotkey: String::new(),
            clean_logs: false,
            fps_cap: 0,
            low_graphics: true,
            lighter_rendering: true,
            render_flags: RenderFlags::default(),
            custom_flags: BTreeMap::new(),
            custom_flags_scope: FlagScope::Global,
            lock_purchases: true,
            micro_width: 320,
            micro_height: 240,
            tiny_on_launch: false,
            allow_public_networks: true,
            language: String::new(),
            mods_on: true,
            mods_ack: false,
            onboarded: false,
            remote: RemoteSettings::default(),
            auto_backup: AutoBackup::default(),
        }
    }
}

impl Settings {
    pub fn relaunches_on(&self) -> bool {
        self.auto_rejoin || self.auto_restart_on_crash || self.mem_restart_mb > 0 || self.restart_every_h > 0
    }
}

#[derive(Deserialize, TS, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingsPatch {
    #[ts(optional)]
    pub theme: Option<Theme>,
    #[ts(optional)]
    pub tab_layout: Option<TabLayout>,
    #[ts(optional)]
    pub accent: Option<String>,
    #[ts(optional)]
    pub look: Option<Look>,
    #[ts(optional)]
    pub corners: Option<u8>,
    #[ts(optional)]
    pub background_dim: Option<u8>,
    #[ts(optional)]
    pub background_motion: Option<BackgroundMotion>,
    #[ts(optional)]
    pub density: Option<Density>,
    #[ts(optional)]
    pub auto_lock_minutes: Option<u32>,
    #[ts(optional)]
    pub lock_on_session_lock: Option<bool>,
    #[ts(optional)]
    pub clipboard_clear_seconds: Option<u32>,
    #[ts(optional)]
    pub cache_minutes: Option<u32>,
    #[ts(optional)]
    pub protect_shared_login: Option<bool>,
    #[ts(optional)]
    pub launch_delay_ms: Option<u32>,
    #[ts(optional)]
    pub auto_rejoin: Option<bool>,
    #[ts(optional)]
    pub auto_restart_on_crash: Option<bool>,
    #[ts(optional)]
    pub stay_awake: Option<bool>,
    #[ts(optional)]
    pub stuck_detect: Option<bool>,
    #[ts(optional)]
    pub breaker_max: Option<u32>,
    #[ts(optional)]
    pub breaker_window_min: Option<u32>,
    #[ts(optional)]
    pub close_grace_s: Option<u32>,
    #[ts(optional)]
    pub launch_args: Option<String>,
    #[ts(optional)]
    pub close_to_tray: Option<bool>,
    #[ts(optional)]
    pub skip_splash: Option<bool>,
    #[ts(optional)]
    pub seasonal: Option<bool>,
    #[ts(optional)]
    pub protect_main: Option<bool>,
    #[ts(optional)]
    pub mute_on_launch: Option<bool>,
    #[ts(optional)]
    pub window_layout: Option<WindowLayout>,
    #[ts(optional)]
    pub window_titles: Option<WindowTitles>,
    #[ts(optional)]
    pub streamer_mode: Option<bool>,
    #[ts(optional)]
    pub layout_monitor: Option<String>,
    #[ts(optional)]
    pub keep_spots: Option<bool>,
    #[ts(optional)]
    pub mem_restart_mb: Option<u32>,
    #[ts(optional)]
    pub mem_throttle: Option<MemThrottle>,
    #[ts(optional)]
    pub mem_pressure_close_pct: Option<u8>,
    #[ts(optional)]
    pub trim_every_min: Option<u32>,
    #[ts(optional)]
    pub auto_spread: Option<bool>,
    #[ts(optional)]
    pub fair_cap: Option<bool>,
    #[ts(optional)]
    pub load_shield: Option<bool>,
    #[ts(optional)]
    pub tuner: Option<TunerSettings>,
    #[ts(optional)]
    pub frame_timing: Option<bool>,
    #[ts(optional)]
    pub gpu: Option<Gpu>,
    #[ts(optional)]
    pub adaptive: Option<Adaptive>,
    #[ts(optional)]
    pub anti_afk: Option<AntiAfk>,
    #[ts(optional)]
    pub discord: Option<DiscordEvents>,
    #[ts(optional)]
    pub auto_update: Option<bool>,
    #[ts(optional)]
    pub restart_fleet_for_updates: Option<bool>,
    #[ts(optional)]
    pub ask_browser_links: Option<bool>,
    #[ts(optional)]
    pub self_update: Option<bool>,
    #[ts(optional)]
    pub discord_presence: Option<bool>,
    #[ts(optional)]
    pub discord_rpc: Option<DiscordRpc>,
    #[ts(optional)]
    pub online_count: Option<bool>,
    #[ts(optional)]
    pub restart_every_h: Option<u32>,
    #[ts(optional)]
    pub close_after_h: Option<u32>,
    #[ts(optional)]
    pub news: Option<bool>,
    #[ts(optional)]
    pub show_sponsor: Option<bool>,
    #[ts(optional)]
    pub sign_in_watch: Option<bool>,
    #[ts(optional)]
    pub refresh_sessions: Option<bool>,
    #[ts(optional)]
    pub mcp_access: Option<McpAccess>,
    #[ts(optional)]
    pub rolimons_values: Option<bool>,
    #[ts(optional)]
    pub minimize_on_launch: Option<bool>,
    #[ts(optional)]
    pub panic_hotkey: Option<String>,
    #[ts(optional)]
    pub toggle_hotkey: Option<String>,
    #[ts(optional)]
    pub tile_hotkey: Option<String>,
    #[ts(optional)]
    pub minimize_hotkey: Option<String>,
    #[ts(optional)]
    pub next_client_hotkey: Option<String>,
    #[ts(optional)]
    pub prev_client_hotkey: Option<String>,
    #[ts(optional)]
    pub clean_logs: Option<bool>,
    #[ts(optional)]
    pub fps_cap: Option<u32>,
    #[ts(optional)]
    pub low_graphics: Option<bool>,
    #[ts(optional)]
    pub lighter_rendering: Option<bool>,
    #[ts(optional)]
    pub render_flags: Option<RenderFlags>,
    #[ts(optional)]
    pub custom_flags: Option<BTreeMap<String, String>>,
    #[ts(optional)]
    pub custom_flags_scope: Option<FlagScope>,
    #[ts(optional)]
    pub lock_purchases: Option<bool>,
    #[ts(optional)]
    pub micro_width: Option<u32>,
    #[ts(optional)]
    pub micro_height: Option<u32>,
    #[ts(optional)]
    pub tiny_on_launch: Option<bool>,
    #[ts(optional)]
    pub allow_public_networks: Option<bool>,
    #[ts(optional)]
    pub language: Option<String>,
    #[ts(optional)]
    pub mods_on: Option<bool>,
    #[ts(optional)]
    pub mods_ack: Option<bool>,
    #[ts(optional)]
    pub onboarded: Option<bool>,
    #[ts(optional)]
    pub remote: Option<RemoteSettings>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LogsCleaned {
    pub files: u32,
    #[ts(type = "number")]
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Subscription {
    None,
    Premium,
    Plus,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PresenceKind {
    Offline,
    Online,
    InGame,
    Studio,
    Unknown,
}

impl PresenceKind {
    pub fn from_code(code: i64) -> Self {
        match code {
            0 => Self::Offline,
            1 => Self::Online,
            2 => Self::InGame,
            3 => Self::Studio,
            other => {
                log::debug!("unrecognised presence code {other}");
                Self::Unknown
            }
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Presence {
    pub kind: PresenceKind,
    pub last_location: Option<String>,
    pub place_id: Option<i64>,
    pub root_place_id: Option<i64>,
    pub universe_id: Option<i64>,
    pub game_id: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountPresence {
    pub account_id: i64,
    pub presence: Presence,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Headshot {
    pub account_id: i64,
    pub url: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountInfo {
    pub account_id: i64,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub description: String,
    pub created: Option<String>,
    pub is_banned: bool,
    pub verified_badge: bool,
    pub headshot_url: Option<String>,
    pub robux: Option<i64>,
    pub subscription: Option<Subscription>,
    pub friends: Option<i64>,
    pub followers: Option<i64>,
    pub following: Option<i64>,
    pub email_verified: Option<bool>,
    pub two_step_methods: Option<Vec<String>>,
    #[serde(default)]
    pub pin_enabled: Option<bool>,
    #[serde(default)]
    pub phone_verified: Option<bool>,
    #[serde(default)]
    pub age_checked: Option<bool>,
    pub presence: Option<Presence>,
    pub fetched_at: i64,
    pub unavailable: Vec<String>,
}

#[derive(Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ConflictPolicy {
    Skip,
    Replace,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ImportReport {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
    pub failed: u32,
    pub settings: Option<bool>,
    #[serde(default)]
    pub failures: Vec<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CookieExport {
    pub path: String,
    pub count: u32,
    pub skipped: u32,
    pub deletes_at: i64,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FriendReport {
    pub added: u32,
    pub already: u32,
    pub failed: u32,
    pub challenged: Vec<i64>,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SignOutReport {
    pub done: u32,
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum LaunchTarget {
    Place { place_id: i64, launch_data: Option<String> },
    Server { place_id: i64, job_id: String },
    PrivateLink { place_id: i64, link_code: String },
    PrivateAccess { place_id: i64, access_code: String },
    ShareLink { code: String, link_type: String },
    ShareLinkV2 { code: String },
    Universe { universe_id: i64 },
    FollowUser { user_id: i64 },
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[ts(export)]
pub enum ParsedInput {
    Target { target: LaunchTarget },
    JobIdOnly { job_id: String },
    Username { name: String },
    Invalid { reason: String },
    Unsupported { reason: String },
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Favourite {
    pub id: i64,
    pub name: String,
    pub target: LaunchTarget,
    pub account_ids: Vec<i64>,
    pub in_tray: bool,
    pub sort_order: i64,
    pub options: FavouriteOptions,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct FavouriteOptions {
    pub same_server: Option<SameServer>,
    pub fps_cap: Option<u32>,
    pub group_ids: Vec<i64>,
    pub hotkey: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::performance::Profile>,
}

#[derive(Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ShortcutPlace {
    Desktop,
    Start,
}

#[derive(Deserialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FavouriteInput {
    #[ts(optional)]
    pub id: Option<i64>,
    pub name: String,
    pub target: LaunchTarget,
    pub account_ids: Vec<i64>,
    pub in_tray: bool,
    #[ts(optional)]
    pub options: Option<FavouriteOptions>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct JoinCandidate {
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub account_id: Option<i64>,
    pub presence: Presence,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UserRef {
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LaunchInfo {
    pub account_id: i64,
    pub pid: u32,
    pub browser_tracker_id: i64,
    pub place_id: Option<i64>,
    pub started_at: i64,
    pub via_bootstrapper: bool,
    pub warning: Option<String>,
    pub fps_cap: Option<u32>,
    #[serde(skip)]
    #[ts(skip)]
    pub fps_in_force: Option<u16>,
    #[serde(skip)]
    #[ts(skip)]
    pub fps_source: FpsSource,
    #[serde(skip)]
    #[ts(skip)]
    pub pid_start: Option<u64>,
    #[serde(skip)]
    #[ts(skip)]
    pub universe_id: Option<i64>,
    #[serde(skip)]
    #[ts(skip)]
    pub gpu: Option<Gpu>,
}

/// The layer that set a launch's FPS cap, from the strongest: the launch itself, the account, its performance profile, the game's rule,
/// its group, the global setting, the Tuner's pick; `Roblox` when every layer left Roblox's own setting.
#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FpsSource {
    Explicit,
    Own,
    Profile,
    Rule,
    Group,
    Global,
    Tuner,
    #[default]
    Roblox,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum InstanceState {
    Starting,
    Joining,
    InGame,
    Disconnected,
    Exited,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Instance {
    pub id: String,
    pub account_id: i64,
    pub pid: u32,
    pub state: InstanceState,
    pub target: LaunchTarget,
    pub place_id: Option<i64>,
    pub job_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub via_bootstrapper: bool,
    pub note: Option<String>,
    pub rejoins: u32,
    pub limits: Limits,
    pub anti_afk: bool,
    pub afk_at: Option<i64>,
    pub throttled: bool,
    pub micro: bool,
    #[serde(default)]
    #[ts(skip)]
    pub micro_size: Option<(u32, u32)>,
    /// The FPS cap picked for this launch alone, which a rejoin or move passes on; not always the cap in force.
    pub fps_cap: Option<u32>,
    /// None when the client kept its own Roblox setting.
    #[serde(default)]
    pub fps_in_force: Option<u16>,
    #[serde(default)]
    pub fps_source: FpsSource,
    #[serde(default, skip_deserializing)]
    pub relaunching: bool,
    #[serde(default, skip_deserializing)]
    pub relaunch_problem: Option<String>,
    #[serde(default)]
    pub sign_in_problem: bool,
    #[serde(default, skip_deserializing)]
    pub applied_limits: Limits,
    #[serde(default)]
    pub held: bool,
    #[serde(default, skip_deserializing)]
    pub advice: Option<crate::instances::reasons::ReasonAdvice>,
    #[serde(default, skip_deserializing)]
    pub next: Vec<NextAction>,
    #[serde(default)]
    #[ts(skip)]
    pub universe_id: Option<i64>,
    #[serde(default)]
    pub gpu: Option<Gpu>,
    #[serde(default)]
    pub gpu_adapter: Option<String>,
    #[serde(default, skip_deserializing)]
    pub tuned: Option<crate::instances::tuner::Tuned>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NextKind {
    AntiAfk,
    Restart,
    Close,
    Relaunch,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NextAction {
    pub kind: NextKind,
    pub at: i64,
}

#[cfg(test)]
impl Instance {
    pub fn sample() -> Self {
        Self {
            id: "i1".into(),
            account_id: 1,
            pid: 100,
            state: InstanceState::InGame,
            target: LaunchTarget::Place { place_id: 1818, launch_data: None },
            place_id: Some(1818),
            job_id: None,
            started_at: 0,
            ended_at: None,
            via_bootstrapper: false,
            note: None,
            rejoins: 0,
            limits: Limits::default(),
            anti_afk: true,
            afk_at: None,
            throttled: false,
            micro: false,
            micro_size: None,
            fps_cap: None,
            fps_in_force: None,
            fps_source: FpsSource::Roblox,
            relaunching: false,
            relaunch_problem: None,
            sign_in_problem: false,
            applied_limits: Limits::default(),
            held: false,
            advice: None,
            next: Vec::new(),
            universe_id: None,
            gpu: None,
            gpu_adapter: None,
            tuned: None,
        }
    }
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
#[ts(export)]
pub struct Limits {
    pub cpu_cap: Option<u8>,
    pub eco: bool,
    pub trim_every_min: Option<u32>,
    #[ts(type = "number | null")]
    pub affinity: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub boost: bool,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SystemUsage {
    pub cpu_pct: Option<f64>,
    pub mem_used_mb: f64,
    pub mem_total_mb: f64,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameRule {
    pub universe_id: i64,
    pub name: String,
    pub profile: crate::performance::Profile,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OwnUsage {
    pub cpu_pct: Option<f64>,
    pub memory_mb: f64,
    pub private_mb: f64,
    pub processes: u32,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ClientMetrics {
    pub instance_id: String,
    pub pid: u32,
    pub cpu_pct: Option<f64>,
    pub memory_mb: f64,
    pub private_mb: f64,
    pub read_bps: Option<f64>,
    pub write_bps: Option<f64>,
    pub gpu_pct: Option<f64>,
    pub gpu_mem_mb: Option<f64>,
    pub fps: Option<f64>,
    pub fps_low: Option<f64>,
    /// Why `fps` is None while frame timing runs; None when there is nothing to explain.
    pub frame_why: Option<crate::instances::tuner::FrameWhy>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum FrameTiming {
    Idle,
    On,
    NeedsAccess,
    SignOut,
    Failed,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BandwidthStatus {
    pub kbps: u32,
    pub active: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MultiInstanceStatus {
    pub enabled: bool,
    pub active: bool,
    pub protect_shared_login: bool,
    pub blocked_by: Vec<u32>,
    pub message: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SameServer {
    #[default]
    Off,
    PickFirst,
    FollowFirst,
    OwnPrivate,
    RandomPublic,
    Closest,
    MostFull,
    MostEmpty,
}

impl SameServer {
    pub fn spreads(self) -> bool {
        matches!(self, Self::OwnPrivate | Self::RandomPublic | Self::Closest | Self::MostFull | Self::MostEmpty)
    }
}

#[derive(Deserialize, TS, Clone, Debug)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BulkRequest {
    pub account_ids: Vec<i64>,
    pub target: LaunchTarget,
    pub delay_ms: u32,
    pub same_server: SameServer,
    #[serde(default)]
    pub fps_cap: Option<u32>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum BulkStage {
    Queued,
    Ticket,
    Starting,
    Joining,
    InGame,
    Done,
    Failed { message: String },
    Cancelled,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BulkItem {
    pub account_id: i64,
    pub user_id: i64,
    pub stage: BulkStage,
    pub instance_id: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MonitorInfo {
    pub id: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BulkProgress {
    pub batch_id: String,
    pub target: LaunchTarget,
    pub same_server: SameServer,
    pub delay_ms: u32,
    pub job_id: Option<String>,
    pub items: Vec<BulkItem>,
    pub stopped: Option<String>,
    pub done: bool,
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ServerOrder {
    OccupancyDesc,
    OccupancyAsc,
    Recommended,
    BestLatency,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameServer {
    pub id: String,
    pub playing: i32,
    pub max_players: i32,
    pub fps: Option<f64>,
    pub ping: Option<i64>,
    pub friend_count: Option<i32>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServerPage {
    pub servers: Vec<GameServer>,
    pub next_cursor: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameInfo {
    pub place_id: i64,
    pub universe_id: i64,
    pub root_place_id: i64,
    pub name: String,
    pub creator: String,
    pub playing: i64,
    pub visits: i64,
    pub max_players: i32,
    pub icon_url: Option<String>,
    pub private_servers: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrivateServer {
    pub vip_server_id: i64,
    pub name: String,
    pub owner_id: Option<i64>,
    pub owner_name: Option<String>,
    pub playing: i32,
    pub max_players: i32,
    pub job_id: Option<String>,
    pub access_code: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PrivateServerPage {
    pub servers: Vec<PrivateServer>,
    pub next_cursor: Option<String>,
    pub join_restricted: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobloxClient {
    pub path: Option<String>,
    pub bootstrapper: bool,
    pub version: Option<String>,
    pub latest: Option<String>,
    pub outdated: bool,
    pub build: Option<String>,
    pub multi: MultiHealth,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
#[ts(export)]
pub enum MultiHealth {
    Untested,
    Ok { clients: u32 },
    Broken,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum LauncherKind {
    Roblox,
    Bootstrapper,
    Roalt,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobloxLauncher {
    pub kind: LauncherKind,
    pub name: String,
    pub path: String,
    pub current: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QaUser {
    pub id: String,
    pub name: String,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QaCode {
    pub code: String,
    pub user: QaUser,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct QaStatus {
    pub visible: bool,
    pub build: bool,
    pub user: Option<QaUser>,
    pub lease_until: Option<i64>,
    pub locked: bool,
    pub pre_qa: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AppUpdate {
    pub current: String,
    pub available: Option<String>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum NewsSource {
    Roalt,
    Devforum,
    Newsroom,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NewsItem {
    pub id: String,
    pub source: NewsSource,
    pub title: String,
    pub summary: String,
    pub url: String,
    pub published: String,
    pub version: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct News {
    pub items: Vec<NewsItem>,
    pub failed: Vec<NewsSource>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Sponsor {
    pub name: String,
    pub text: String,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Extras {
    pub sponsor: Option<Sponsor>,
    pub supporters: Vec<String>,
    pub stances: BTreeMap<String, Stance>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum StanceLevel {
    Allowed,
    Tolerated,
    YourCall,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Stance {
    pub level: StanceLevel,
    pub url: Option<String>,
    pub changed: Option<String>,
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(tag = "stage", rename_all = "camelCase")]
#[ts(export)]
pub enum InstallProgress {
    Downloading { percent: u8 },
    Verifying,
    Installing,
    Done,
    Error { message: String },
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DataDir {
    pub path: String,
    pub overridden: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CrashKind {
    Crash,
    Disconnect,
    Hang,
    Mem,
    Timed,
}

impl CrashKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::Disconnect => "disconnect",
            Self::Hang => "hang",
            Self::Mem => "mem",
            Self::Timed => "timed",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "disconnect" => Self::Disconnect,
            "timed" => Self::Timed,
            "hang" => Self::Hang,
            "mem" => Self::Mem,
            "crash" => Self::Crash,
            other => {
                log::debug!("unrecognised crash kind {other:?}");
                Self::Crash
            }
        }
    }
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ActivityKind {
    Launch,
    Drop,
    Crash,
    Hang,
    SignIn,
    Restart,
    GaveUp,
    Breaker,
    Throttled,
    Refused,
    BatchDone,
    AfkBlocked,
    AfkMissed,
    Held,
    Closed,
    Outage,
    Recovered,
    Woke,
    FleetUpdated,
    Tuned,
    Agent,
    Unlocked,
}

impl ActivityKind {
    const ALL: [Self; 22] = [
        Self::Launch,
        Self::Drop,
        Self::Crash,
        Self::Hang,
        Self::SignIn,
        Self::Restart,
        Self::GaveUp,
        Self::Breaker,
        Self::Throttled,
        Self::Refused,
        Self::BatchDone,
        Self::AfkBlocked,
        Self::AfkMissed,
        Self::Held,
        Self::Closed,
        Self::Outage,
        Self::Recovered,
        Self::Woke,
        Self::FleetUpdated,
        Self::Tuned,
        Self::Agent,
        Self::Unlocked,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Launch => "launch",
            Self::Drop => "drop",
            Self::Crash => "crash",
            Self::Hang => "hang",
            Self::SignIn => "sign_in",
            Self::Restart => "restart",
            Self::GaveUp => "gave_up",
            Self::Breaker => "breaker",
            Self::Throttled => "throttled",
            Self::Refused => "refused",
            Self::BatchDone => "batch_done",
            Self::AfkBlocked => "afk_blocked",
            Self::AfkMissed => "afk_missed",
            Self::Held => "held",
            Self::Closed => "closed",
            Self::Outage => "outage",
            Self::Recovered => "recovered",
            Self::Woke => "woke",
            Self::FleetUpdated => "fleet_updated",
            Self::Tuned => "tuned",
            Self::Agent => "agent",
            Self::Unlocked => "unlocked",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ActivityEvent {
    pub id: i64,
    pub at: i64,
    pub account_id: Option<i64>,
    pub instance_id: Option<String>,
    pub kind: ActivityKind,
    pub detail: Option<String>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SecurityEventKind {
    UnlockFailed,
    UnlockedAfterFailures,
    CookieRevealed,
    CookieCopied,
    CookiesExported,
    BackupExported,
    BackupImported,
    AutoBackupSet,
    MasterSet,
    MasterChanged,
    MasterRemoved,
    RecoveryCreated,
    RecoveryUsed,
    DeviceApproved,
    DeviceRemoved,
}

impl SecurityEventKind {
    const ALL: [Self; 15] = [
        Self::UnlockFailed,
        Self::UnlockedAfterFailures,
        Self::CookieRevealed,
        Self::CookieCopied,
        Self::CookiesExported,
        Self::BackupExported,
        Self::BackupImported,
        Self::AutoBackupSet,
        Self::MasterSet,
        Self::MasterChanged,
        Self::MasterRemoved,
        Self::RecoveryCreated,
        Self::RecoveryUsed,
        Self::DeviceApproved,
        Self::DeviceRemoved,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnlockFailed => "unlock_failed",
            Self::UnlockedAfterFailures => "unlocked_after_failures",
            Self::CookieRevealed => "cookie_revealed",
            Self::CookieCopied => "cookie_copied",
            Self::CookiesExported => "cookies_exported",
            Self::BackupExported => "backup_exported",
            Self::BackupImported => "backup_imported",
            Self::AutoBackupSet => "auto_backup_set",
            Self::MasterSet => "master_set",
            Self::MasterChanged => "master_changed",
            Self::MasterRemoved => "master_removed",
            Self::RecoveryCreated => "recovery_created",
            Self::RecoveryUsed => "recovery_used",
            Self::DeviceApproved => "device_approved",
            Self::DeviceRemoved => "device_removed",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecurityEvent {
    pub id: i64,
    pub at: i64,
    pub account_id: Option<i64>,
    pub kind: SecurityEventKind,
    pub detail: Option<String>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum Feature {
    Roblox,
    News,
    Extras,
    Online,
    Rolimons,
    Discord,
    Update,
    Remote,
    Push,
    Qa,
    Bench,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct HostUse {
    pub host: String,
    pub feature: Feature,
    pub count: u32,
    pub last_at: i64,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CopyState {
    Match,
    Mismatch,
    Unlisted,
    Dev,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CopyCheck {
    pub sha256: String,
    pub version: String,
    pub state: Option<CopyState>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NightRow {
    pub account_id: i64,
    pub drops: u32,
    pub rejoined: u32,
    pub restarts: u32,
    pub gave_up: u32,
    pub sign_in: bool,
    pub last_reason: Option<String>,
    pub needs_you: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NightReport {
    pub from: i64,
    pub to: i64,
    pub rows: Vec<NightRow>,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CheckId {
    WindowsRestart,
    UpdateHold,
    SignIn,
    Rejoin,
    Alerts,
    Commit,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum CheckLevel {
    Fail,
    Warn,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Check {
    pub id: CheckId,
    pub level: CheckLevel,
    pub detail: Option<String>,
    pub count: Option<u32>,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum OsCheckId {
    Commit,
    PowerPlan,
    BackgroundRecording,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OsCheck {
    pub id: OsCheckId,
    pub ok: bool,
    pub params: BTreeMap<String, f64>,
    pub undo: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameSort {
    pub id: String,
    pub name: String,
    pub games: Vec<PopularGame>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PopularGame {
    pub universe_id: i64,
    pub root_place_id: i64,
    pub name: String,
    pub playing: i64,
    pub up_votes: i64,
    pub down_votes: i64,
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameSearch {
    pub games: Vec<PopularGame>,
    pub players: Vec<UserRef>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameStats {
    pub universe_id: i64,
    pub playing: i64,
    pub visits: i64,
    pub favourites: i64,
    pub max_players: i32,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub genre: Option<String>,
    pub subgenre: Option<String>,
    pub up_votes: Option<i64>,
    pub down_votes: Option<i64>,
    pub passes: Option<Vec<GamePass>>,
    pub badges: Option<Vec<GameBadge>>,
    pub more_passes: bool,
    pub more_badges: bool,
    pub age_rating: Option<AgeRating>,
    pub avatar_type: Option<String>,
    pub copying: Option<bool>,
    pub places: Option<i64>,
    pub servers: Option<i64>,
    pub group_members: Option<i64>,
    pub archived: Option<bool>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgeRating {
    pub label: String,
    pub minimum_age: Option<i64>,
    pub descriptors: Vec<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerStats {
    pub user_id: i64,
    pub name: String,
    pub display_name: String,
    pub verified: bool,
    pub banned: bool,
    pub created: Option<String>,
    pub headshot_url: Option<String>,
    pub friends: Option<i64>,
    pub followers: Option<i64>,
    pub following: Option<i64>,
    pub presence: Option<PlayerPresence>,
    pub groups: Option<Vec<PlayerGroup>>,
    pub badges: Option<Vec<RobloxBadge>>,
    pub games: Option<Vec<PlayerGame>>,
    pub more_games: bool,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerPresence {
    pub kind: i64,
    pub place: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerGroup {
    pub id: i64,
    pub name: String,
    pub role: String,
    pub members: i64,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobloxBadge {
    pub id: i64,
    pub name: String,
    pub image_url: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerGame {
    pub universe_id: i64,
    pub place_id: i64,
    pub name: String,
    pub visits: i64,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayerValue {
    pub private: bool,
    pub busy: bool,
    pub value: Option<AccountValue>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GamePass {
    pub id: i64,
    pub name: String,
    pub price: Option<i64>,
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GameBadge {
    pub id: i64,
    pub name: String,
    pub awarded: i64,
    pub awarded_yesterday: i64,
    pub win_rate: f64,
    pub icon_url: Option<String>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountValue {
    pub count: u32,
    pub rap: i64,
    pub value: Option<i64>,
    pub top: Vec<LimitedItem>,
    pub partial: bool,
    pub fetched_at: i64,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LimitedItem {
    pub asset_id: i64,
    pub name: String,
    pub copies: u32,
    pub rap: i64,
    pub rolimons: Option<RolimonsItem>,
}

#[derive(Serialize, Deserialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RolimonsItem {
    pub name: String,
    pub rap: Option<i64>,
    pub value: Option<i64>,
    pub demand: Option<u8>,
    pub trend: Option<u8>,
    pub projected: bool,
    pub hyped: bool,
    pub rare: bool,
    pub acronym: Option<String>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Market {
    pub fetched_at: Option<i64>,
    pub items: Vec<(i64, RolimonsItem)>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaytimeRow {
    pub account_id: i64,
    pub place_id: i64,
    pub ms: i64,
    pub last_played: i64,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ServerVisit {
    pub place_id: i64,
    pub job_id: String,
    pub private: bool,
    #[ts(type = "number")]
    pub joined_at: i64,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlayedServer {
    pub place_id: i64,
    pub job_id: String,
    pub private: bool,
    pub joined_at: i64,
    pub account_ids: Vec<i64>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlaytimeDay {
    pub account_id: i64,
    pub day: i32,
    pub ms: i64,
}

#[derive(Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum RobuxKind {
    Purchase,
    Sale,
    GroupPayout,
    PremiumStipend,
}

impl RobuxKind {
    pub fn path(self) -> &'static str {
        match self {
            Self::Purchase => "Purchase",
            Self::Sale => "Sale",
            Self::GroupPayout => "GroupPayout",
            Self::PremiumStipend => "PremiumStipend",
        }
    }
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobuxTransaction {
    pub created: Option<String>,
    pub amount: i64,
    pub what: String,
    pub who: String,
    pub pending: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct RobuxTotals {
    pub incoming: Option<i64>,
    pub outgoing: Option<i64>,
    pub pending: Option<i64>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Crash {
    pub id: i64,
    pub instance_id: String,
    pub account_id: i64,
    pub kind: CrashKind,
    pub at: i64,
    pub uptime_ms: i64,
    pub reason: Option<String>,
    pub place_id: Option<i64>,
    pub has_log: bool,
    pub verdict: Option<String>,
    pub advice: Option<crate::instances::reasons::ReasonAdvice>,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Notice {
    pub error: bool,
    pub message: String,
}

#[derive(Serialize, Deserialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PlatformOs {
    Windows,
    Macos,
    Linux,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlatformCaps {
    pub os: PlatformOs,
    pub multi_instance: bool,
    pub live_previews: bool,
    pub overlay_thumbs: bool,
    pub window_control: bool,
    pub window_min_resize: bool,
    pub anti_afk: bool,
    pub remote_input: bool,
    pub cpu_hard_cap: bool,
    pub eco_mode: bool,
    pub core_affinity: bool,
    pub memory_trim: bool,
    pub per_client_mute: bool,
    pub frame_timing: bool,
    pub gpu_lanes: bool,
    pub bandwidth_limit: bool,
    pub mods: bool,
    pub ram_import: bool,
    pub os_biometric: bool,
    pub os_keyring: bool,
    pub spend_lock_strict: bool,
    pub desktop_shortcuts: bool,
    pub jump_list: bool,
    pub system_shutdown: bool,
    pub boot_checks: bool,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct MacPermissions {
    pub screen_recording: bool,
    pub accessibility: bool,
}

#[cfg(test)]
mod remote_settings_tests {
    use super::*;

    #[test]
    fn the_old_default_relay_loads_as_the_new_one() {
        let old: RemoteSettings = serde_json::from_str(r#"{"enabled":true,"relayUrl":"wss://roalt.dev/ws/remote"}"#).unwrap();
        assert_eq!(old.relay_url, RemoteSettings::default().relay_url);
        assert!(old.enabled);
        let custom: RemoteSettings = serde_json::from_str(r#"{"relayUrl":"wss://relay.example/ws"}"#).unwrap();
        assert_eq!(custom.relay_url, "wss://relay.example/ws");
        assert!(!serde_json::to_string(&old).unwrap().contains(LEGACY_RELAY_URL));
    }
}

#[cfg(test)]
mod activity_kind_tests {
    use super::*;

    #[test]
    fn every_kind_round_trips() {
        for k in ActivityKind::ALL {
            assert_eq!(ActivityKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(ActivityKind::parse("nope"), None);
    }
}
