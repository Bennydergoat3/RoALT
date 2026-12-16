import { invoke as rawInvoke, type InvokeArgs } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { BenchEstimate } from "./bindings/BenchEstimate";
import type { BenchPreset } from "./bindings/BenchPreset";
import type { BenchRequest } from "./bindings/BenchRequest";
import type { BenchStatus } from "./bindings/BenchStatus";
import type { AccountInfo } from "./bindings/AccountInfo";
import type { BrowseNav } from "./bindings/BrowseNav";
import type { GameSearch } from "./bindings/GameSearch";
import type { GameSort } from "./bindings/GameSort";
import type { GameStats } from "./bindings/GameStats";
import type { AccountValue } from "./bindings/AccountValue";
import type { PlaytimeRow } from "./bindings/PlaytimeRow";
import type { PaneRect } from "./bindings/PaneRect";
import type { ThumbPlace } from "./bindings/ThumbPlace";
import type { AccountPatch } from "./bindings/AccountPatch";
import type { AccountPresence } from "./bindings/AccountPresence";
import type { AccountSummary } from "./bindings/AccountSummary";
import type { AppUpdate } from "./bindings/AppUpdate";
import type { QaCode } from "./bindings/QaCode";
import type { QaStatus } from "./bindings/QaStatus";
import type { BandwidthStatus } from "./bindings/BandwidthStatus";
import type { BulkProgress } from "./bindings/BulkProgress";
import type { BulkRequest } from "./bindings/BulkRequest";
import type { ClientMetrics } from "./bindings/ClientMetrics";
import type { FrameTiming } from "./bindings/FrameTiming";
import type { RampPlan } from "./bindings/RampPlan";
import type { SuggestionChoice } from "./bindings/SuggestionChoice";
import type { TunerDecision } from "./bindings/TunerDecision";
import type { TunerStatus } from "./bindings/TunerStatus";
import type { SystemUsage } from "./bindings/SystemUsage";
import type { OwnUsage } from "./bindings/OwnUsage";
import type { Profile } from "./bindings/Profile";
import type { GameRule } from "./bindings/GameRule";
import type { Benchmark } from "./bindings/Benchmark";
import type { Specs } from "./bindings/Specs";
import type { Insight } from "./bindings/Insight";
import type { GpuAdapter } from "./bindings/GpuAdapter";
import type { ServerVisit } from "./bindings/ServerVisit";
import type { PlayedServer } from "./bindings/PlayedServer";
import type { ConflictPolicy } from "./bindings/ConflictPolicy";
import type { Crash } from "./bindings/Crash";
import type { ActivityEvent } from "./bindings/ActivityEvent";
import type { SecurityEvent } from "./bindings/SecurityEvent";
import type { CopyCheck } from "./bindings/CopyCheck";
import type { HostUse } from "./bindings/HostUse";
import type { NightReport } from "./bindings/NightReport";
import type { Check } from "./bindings/Check";
import type { OsCheck } from "./bindings/OsCheck";
import type { OsCheckId } from "./bindings/OsCheckId";
import type { ShortcutPlace } from "./bindings/ShortcutPlace";
import type { DataDir } from "./bindings/DataDir";
import type { DiscordStatus } from "./bindings/DiscordStatus";
import type { ErrorPayload } from "./bindings/ErrorPayload";
import type { Favourite } from "./bindings/Favourite";
import type { FavouriteInput } from "./bindings/FavouriteInput";
import type { GameInfo } from "./bindings/GameInfo";
import type { Group } from "./bindings/Group";
import type { GroupInput } from "./bindings/GroupInput";
import type { Headshot } from "./bindings/Headshot";
import type { ImportReport } from "./bindings/ImportReport";
import type { AutoBackupStatus } from "./bindings/AutoBackupStatus";
import type { BackupCounts } from "./bindings/BackupCounts";
import type { ConfigCounts } from "./bindings/ConfigCounts";
import type { ConfigDiff } from "./bindings/ConfigDiff";
import type { FriendReport } from "./bindings/FriendReport";
import type { SignOutReport } from "./bindings/SignOutReport";
import type { CookieExport } from "./bindings/CookieExport";
import type { InstallProgress } from "./bindings/InstallProgress";
import type { Instance } from "./bindings/Instance";
import type { JoinCandidate } from "./bindings/JoinCandidate";
import type { LaunchInfo } from "./bindings/LaunchInfo";
import type { LaunchTarget } from "./bindings/LaunchTarget";
import type { Limits } from "./bindings/Limits";
import type { LogsCleaned } from "./bindings/LogsCleaned";
import type { Market } from "./bindings/Market";
import type { ModsList } from "./bindings/ModsList";
import type { ModImported } from "./bindings/ModImported";
import type { MultiInstanceStatus } from "./bindings/MultiInstanceStatus";
import type { Notice } from "./bindings/Notice";
import type { Online } from "./bindings/Online";
import type { ParsedInput } from "./bindings/ParsedInput";
import type { PrivateServerPage } from "./bindings/PrivateServerPage";
import type { NetworkStatus } from "./bindings/NetworkStatus";
import type { Extras } from "./bindings/Extras";
import type { News } from "./bindings/News";
import type { RobloxClient } from "./bindings/RobloxClient";
import type { RobloxLauncher } from "./bindings/RobloxLauncher";
import type { ServerOrder } from "./bindings/ServerOrder";
import type { ServerPage } from "./bindings/ServerPage";
import type { MonitorInfo } from "./bindings/MonitorInfo";
import type { RpcPreview } from "./bindings/RpcPreview";
import type { Settings } from "./bindings/Settings";
import type { SettingsPatch } from "./bindings/SettingsPatch";
import type { PlaytimeDay } from "./bindings/PlaytimeDay";
import type { RobuxKind } from "./bindings/RobuxKind";
import type { RobuxTotals } from "./bindings/RobuxTotals";
import type { RobuxTransaction } from "./bindings/RobuxTransaction";
import type { UserRef } from "./bindings/UserRef";
import type { VaultMode } from "./bindings/VaultMode";
import type { VaultStatus } from "./bindings/VaultStatus";
import type { MacPermissions } from "./bindings/MacPermissions";
import type { PlatformCaps } from "./bindings/PlatformCaps";
import type { PlatformOs } from "./bindings/PlatformOs";
import type { RemoteDevice } from "./bindings/RemoteDevice";
import type { RemotePairPending } from "./bindings/RemotePairPending";
import type { RemotePairSession } from "./bindings/RemotePairSession";
import type { RemoteRole } from "./bindings/RemoteRole";
import type { RemoteState } from "./bindings/RemoteState";
import type { RemoteStatus } from "./bindings/RemoteStatus";

export type {
  AccountInfo, AccountPresence, Headshot,
  Favourite, JoinCandidate, LaunchInfo, LaunchTarget, ParsedInput, UserRef,
  ActivityEvent, BandwidthStatus, ClientMetrics, FrameTiming, OwnUsage, Crash, Insight, DiscordStatus, Instance, MultiInstanceStatus, BulkProgress, BulkRequest, ServerOrder, ServerPage, GameInfo, PrivateServerPage, RobloxClient, RobloxLauncher,
  AccountPatch, AccountSummary, ConflictPolicy, ErrorPayload, Group,
  ImportReport, InstallProgress, MacPermissions, PlatformCaps, PlatformOs, Settings, SettingsPatch, VaultMode, VaultStatus,
  RemoteDevice, RemotePairPending, RemotePairSession, RemoteRole, RemoteState,
  QaCode,
  QaStatus,
};
export type { AccountStatus } from "./bindings/AccountStatus";
export type { McpAccess } from "./bindings/McpAccess";
export type { NewsItem } from "./bindings/NewsItem";
export type { NewsSource } from "./bindings/NewsSource";
export type { Profile } from "./bindings/Profile";
export type { GameRule } from "./bindings/GameRule";
export type { ServerVisit } from "./bindings/ServerVisit";
export type { PlayedServer } from "./bindings/PlayedServer";
export type { AntiAfk } from "./bindings/AntiAfk";
export type { BulkStage } from "./bindings/BulkStage";
export type { CrashKind } from "./bindings/CrashKind";
export type { ActivityKind } from "./bindings/ActivityKind";
export type { SecurityEvent } from "./bindings/SecurityEvent";
export type { SecurityEventKind } from "./bindings/SecurityEventKind";
export type { CopyState } from "./bindings/CopyState";
export type { NightReport } from "./bindings/NightReport";
export type { Check } from "./bindings/Check";
export type { NightRow } from "./bindings/NightRow";
export type { Density } from "./bindings/Density";
export type { DiscordEvents } from "./bindings/DiscordEvents";
export type { DiscordRpc } from "./bindings/DiscordRpc";
export type { GameServer } from "./bindings/GameServer";
export type { PrivateServer } from "./bindings/PrivateServer";
export type { SameServer } from "./bindings/SameServer";
export type { InstanceState } from "./bindings/InstanceState";
export type { Limits } from "./bindings/Limits";
export type { Presence } from "./bindings/Presence";
export type { PresenceKind } from "./bindings/PresenceKind";
export type { BrowsePage } from "./bindings/BrowsePage";
export type { BrowsePlay } from "./bindings/BrowsePlay";
export type { BrowseBlocked } from "./bindings/BrowseBlocked";
export type { PaneRect, GameStats, AccountValue };
export type { PopularGame } from "./bindings/PopularGame";
export type { GamePass } from "./bindings/GamePass";
export type { GameBadge } from "./bindings/GameBadge";
export type { LimitedItem } from "./bindings/LimitedItem";
export type { RolimonsItem } from "./bindings/RolimonsItem";
import type { PlayerStats } from "./bindings/PlayerStats";
import type { PlayerValue } from "./bindings/PlayerValue";
export type { PlayerStats, PlayerValue };
import type { PageCard } from "./bindings/PageCard";

export type WindowShow = "focus" | "minimize" | "restore";

export function asError(e: unknown): ErrorPayload {
  if (e && typeof e === "object" && "kind" in e && "message" in e) return e as ErrorPayload;
  return { kind: "internal", message: String(e) };
}

export function debugLog(level: "error" | "warn" | "info" | "debug", message: string) {
  rawInvoke("debug_log", { level, message }).catch(() => {});
}

function invoke<T>(cmd: string, args?: InvokeArgs): Promise<T> {
  return rawInvoke<T>(cmd, args).catch((e: unknown) => {
    if (!(e && typeof e === "object" && "kind" in e && "message" in e)) debugLog("error", `invoke ${cmd} failed: ${String(e)}`);
    throw e;
  });
}

type LogRecord = { level: number; message: string };

export const api = {
  vaultStatus: () => invoke<VaultStatus>("vault_status"),
  vaultUnlock: (password: string) => invoke<void>("vault_unlock", { password }),
  vaultLock: () => invoke<void>("vault_lock"),
  vaultSetMode: (mode: VaultMode, currentPassword?: string, newPassword?: string) =>
    invoke<void>("vault_set_mode", { mode, currentPassword, newPassword }),
  vaultRecover: (code: string, newPassword: string) => invoke<string>("vault_recover", { code, newPassword }),
  vaultRecoveryCreate: (currentPassword: string) => invoke<string>("vault_recovery_create", { currentPassword }),
  vaultRecoverySave: (path: string, code: string) => invoke<void>("vault_recovery_save", { path, code }),
  vaultRecoveryCopy: (code: string) => invoke<void>("vault_recovery_copy", { code }),
  appActivity: () => invoke<void>("app_activity"),
  splashDone: () => invoke<void>("splash_done"),

  accountsList: () => invoke<AccountSummary[]>("accounts_list"),
  accountsRobux: () => invoke<[number, number][]>("accounts_robux"),
  accountAddCookie: (cookie: string) => invoke<AccountSummary>("account_add_cookie", { cookie }),
  accountsImportCookies: (text: string) => invoke<ImportReport>("accounts_import_cookies", { text }),
  accountsImportRam: (path: string) => invoke<ImportReport>("accounts_import_ram", { path }),
  accountAddLogin: (fill?: { username: string; password: string }) => invoke<AccountSummary>("account_add_login", { username: fill?.username, password: fill?.password }),
  accountLoginCancel: () => invoke<void>("account_login_cancel"),
  accountSignInAgain: (id: number) => invoke<AccountSummary>("account_sign_in_again", { id }),
  accountUpdate: (id: number, patch: AccountPatch) => invoke<AccountSummary>("account_update", { id, patch }),
  accountsReorder: (ids: number[]) => invoke<void>("accounts_reorder", { ids }),
  accountsRemove: (ids: number[]) => invoke<void>("accounts_remove", { ids }),
  accountsValidate: (ids?: number[]) => invoke<AccountSummary[]>("accounts_validate", { ids }),
  accountsBefriend: (ids: number[]) => invoke<FriendReport>("accounts_befriend", { ids }),
  accountsSignOutOthers: (ids: number[], password?: string) => invoke<SignOutReport>("accounts_sign_out_others", { ids, password }),
  accountRevealCookie: (id: number, password?: string) => invoke<string>("account_reveal_cookie", { id, password }),
  accountCopyCookie: (id: number, password?: string) => invoke<void>("account_copy_cookie", { id, password }),
  accountsExportCookies: (accountIds?: number[], password?: string) => invoke<CookieExport>("accounts_export_cookies", { accountIds, password }),
  cookieExportDelete: () => invoke<number>("cookie_export_delete"),
  cookieExportReveal: () => invoke<void>("cookie_export_reveal"),

  accountInfo: (id: number, refresh = false) => invoke<AccountInfo>("account_info", { id, refresh }),
  accountInfoCached: (id: number) => invoke<AccountInfo | null>("account_info_cached", { id }),
  accountValue: (id: number, refresh = false) => invoke<AccountValue | null>("account_value", { id, refresh }),
  accountsValues: (ids: number[]) => invoke<[number, AccountValue | null][]>("accounts_values", { ids }),
  accountsHeadshots: () => invoke<Headshot[]>("accounts_headshots"),
  accountsPresence: (ids: number[]) => invoke<AccountPresence[]>("accounts_presence", { ids }),

  targetParse: (input: string) => invoke<ParsedInput>("target_parse", { input }),
  marketItems: () => invoke<Market | null>("market_items"),
  assetThumbnails: (ids: number[]) => invoke<[number, string][]>("asset_thumbnails", { ids }),
  modsList: () => invoke<ModsList>("mods_list"),
  modsImport: (path: string) => invoke<ModImported>("mods_import", { path }),
  modsExport: (id: string, path: string) => invoke<void>("mods_export", { id, path }),
  modsExportName: (id: string) => invoke<string>("mods_export_name", { id }),
  modsRemove: (id: string) => invoke<void>("mods_remove", { id }),
  modsSetOn: (id: string, on: boolean) => invoke<void>("mods_set_on", { id, on }),
  modsReorder: (ids: string[]) => invoke<void>("mods_reorder", { ids }),
  takePendingLink: () => invoke<LaunchTarget | null>("take_pending_link"),
  userLookup: (name: string) => invoke<UserRef>("user_lookup", { name }),
  launch: (accountId: number, target: LaunchTarget, fpsCap?: number | null) =>
    invoke<LaunchInfo>("launch", { accountId, target, fpsCap: fpsCap || null }),
  favouritesList: () => invoke<Favourite[]>("favourites_list"),
  favouriteSave: (input: FavouriteInput) => invoke<Favourite>("favourite_save", { input }),
  favouriteApplyProfile: (id: number) => invoke<void>("favourite_apply_profile", { id }),
  favouriteRemove: (id: number) => invoke<void>("favourite_remove", { id }),
  favouriteShortcut: (id: number, place: ShortcutPlace) => invoke<string>("favourite_shortcut", { id, place }),
  favouritesReorder: (ids: number[]) => invoke<void>("favourites_reorder", { ids }),
  joinCandidates: (accountId: number) => invoke<JoinCandidate[]>("join_candidates", { accountId }),

  instancesList: () => invoke<Instance[]>("instances_list"),
  instanceClose: (id: string, force: boolean) => invoke<void>("instance_close", { id, force }),
  browseOpen: (accountId: number, path: string, rect: PaneRect) => invoke<void>("browse_open", { accountId, path, rect }),
  browseBounds: (rect: PaneRect, shown: boolean) => invoke<void>("browse_bounds", { rect, shown }),
  browseNav: (action: BrowseNav) => invoke<void>("browse_nav", { action }),
  browseClose: () => invoke<void>("browse_close"),
  gamesPopular: () => invoke<GameSort[]>("games_popular"),
  gamesSearch: (query: string) => invoke<GameSearch>("games_search", { query }),
  playtimeList: () => invoke<PlaytimeRow[]>("playtime_list"),
  instanceMove: (id: string, target: LaunchTarget, fpsCap?: number | null) =>
    invoke<LaunchInfo>("instance_move", { id, target, fpsCap: fpsCap || null }),
  instancesCloseAll: () => invoke<void>("instances_close_all"),
  instancesClearEnded: () => invoke<void>("instances_clear_ended"),
  instanceSetLimits: (id: string, limits: Limits) => invoke<void>("instance_set_limits", { id, limits }),
  instancesApplyLimits: (limits: Limits) => invoke<number>("instances_apply_limits", { limits }),
  instanceTrim: (id: string) => invoke<[number, number]>("instance_trim", { id }),
  instanceSetAntiAfk: (id: string, enabled: boolean) => invoke<void>("instance_set_anti_afk", { id, enabled }),
  instanceTakeControl: (id: string, on: boolean) => invoke<void>("instance_take_control", { id, on }),
  instanceThumbnail: (id: string, maxW: number, known: number) => invoke<ArrayBuffer>("instance_thumbnail", { id, maxW, known }),
  instanceThumbs: (places: ThumbPlace[]) => invoke<void>("instance_thumbs", { places }),
  instanceShow: (id: string, what: WindowShow) => invoke<void>("instance_show", { id, what }),
  instancesShowAll: (what: Exclude<WindowShow, "focus">) => invoke<void>("instances_show_all", { what }),
  instanceMicro: (id: string, on: boolean, size?: [number, number]) => invoke<[number, number]>("instance_micro", { id, on, size }),
  instancesTile: (micro: boolean) => invoke<number>("instances_tile", { micro }),
  layoutPreview: (accountIds: number[], running: string) => invoke<void>("layout_preview", { accountIds, running }),
  layoutPreviewStop: () => invoke<void>("layout_preview_stop"),
  monitors: () => invoke<MonitorInfo[]>("monitors"),
  rpcPreview: () => invoke<RpcPreview>("rpc_preview"),
  instancesMetrics:() => invoke<ClientMetrics[]>("instances_metrics"),
  systemUsage: () => invoke<SystemUsage | null>("system_usage"),
  ownUsage: () => invoke<OwnUsage>("own_usage"),
  cpuTopology: () => invoke<number[]>("cpu_topology"),
  instanceStopRelaunch: (id: string) => invoke<void>("instance_stop_relaunch", { id }),
  instancesRetryRelaunch: () => invoke<void>("instances_retry_relaunch"),
  relaunchOutage: () => invoke<number | null>("relaunch_outage"),
  awayReport: () => invoke<NightReport | null>("away_report"),
  awayDismiss: () => invoke<void>("away_dismiss"),
  preflight: () => invoke<Check[]>("preflight"),
  bandwidthStatus: () => invoke<BandwidthStatus>("bandwidth_status"),
  bandwidthApply: (kbps: number) => invoke<BandwidthStatus>("bandwidth_apply", { kbps }),
  frameTimingStatus: () => invoke<FrameTiming>("frame_timing_status"),
  frameTimingAllow: () => invoke<FrameTiming>("frame_timing_allow"),
  multiInstanceStatus: () => invoke<MultiInstanceStatus>("multi_instance_status"),
  multiInstanceSet: (enabled: boolean) => invoke<MultiInstanceStatus>("multi_instance_set", { enabled }),
  multiInstanceTakeOver: () => invoke<MultiInstanceStatus>("multi_instance_take_over"),
  robloxCloseAll: () => invoke<MultiInstanceStatus>("roblox_close_all"),
  panicKill: () => invoke<MultiInstanceStatus>("panic_kill"),
  windowToTray: () => invoke<void>("window_to_tray"),
  appQuit: () => invoke<void>("app_quit"),
  crashesList: () => invoke<Crash[]>("crashes_list"),
  activityList: () => invoke<ActivityEvent[]>("activity_list", { since: null }),
  securityEvents: () => invoke<SecurityEvent[]>("security_events"),
  tunerStatus: () => invoke<TunerStatus>("tuner_status"),
  tunerLog: (beforeId: number | null, limit: number) => invoke<TunerDecision[]>("tuner_log", { beforeId, limit }),
  tunerForget: () => invoke<void>("tuner_forget"),
  tunerCheck: () => invoke<void>("tuner_check"),
  tunerRampStart: (plan: RampPlan) => invoke<void>("tuner_ramp_start", { plan }),
  benchStatus: () => invoke<BenchStatus>("bench_status"),
  benchStart: (request: BenchRequest) => invoke<void>("bench_start", { request }),
  benchStop: () => invoke<void>("bench_stop"),
  benchDelete: () => invoke<void>("bench_delete"),
  benchEstimate: (preset: BenchPreset) => invoke<BenchEstimate>("bench_estimate", { preset }),
  tunerStop: () => invoke<void>("tuner_stop"),
  tunerSuggestion: (id: string, choice: SuggestionChoice) => invoke<void>("tuner_suggestion", { id, choice }),
  tunerPickRemove: (universeId: number) => invoke<void>("tuner_pick_remove", { universeId }),
  selfVerify: (online: boolean) => invoke<CopyCheck>("self_verify", { online }),
  networkLedger: () => invoke<HostUse[]>("network_ledger"),
  diagnosticsText: () => invoke<string>("diagnostics_text"),
  diagnosticsSave: (path: string) => invoke<void>("diagnostics_save", { path }),
  serverHistory: (accountId: number) => invoke<ServerVisit[]>("server_history", { accountId }),
  serverRecent: () => invoke<PlayedServer[]>("server_history_recent"),
  crashOpenLog: (id: number) => invoke<void>("crash_open_log", { id }),

  discordGet: () => invoke<DiscordStatus>("discord_get"),
  discordSet: (url: string | null) => invoke<DiscordStatus>("discord_set", { url }),
  discordTest: () => invoke<void>("discord_test"),

  bulkLaunch: (request: BulkRequest) => invoke<string>("bulk_launch", { request }),
  bulkCancel: (batchId: string) => invoke<void>("bulk_cancel", { batchId }),
  bulkCurrent: () => invoke<BulkProgress | null>("bulk_current"),
  serversList: (placeId: number, order: ServerOrder, excludeFull: boolean, limit: 10 | 25 | 50 | 100, cursor?: string, accountId?: number) =>
    invoke<ServerPage>("servers_list", { placeId, order, excludeFull, limit, cursor, accountId }),
  gameInfo: (placeId: number) => invoke<GameInfo>("game_info", { placeId }),
  gameStats: (universeId: number) => invoke<GameStats>("game_stats", { universeId }),
  browseCard: (card: PageCard | null) => invoke<void>("browse_card", { card }),
  playerStats: (accountId: number, userId: number) => invoke<PlayerStats>("player_stats", { accountId, userId }),
  playerValue: (accountId: number, userId: number, refresh = false) => invoke<PlayerValue>("player_value", { accountId, userId, refresh }),
  targetPlace: (target: LaunchTarget, accountId?: number) => invoke<number>("target_place", { target, accountId }),
  privateServersList: (placeId: number, accountId: number, cursor?: string) =>
    invoke<PrivateServerPage>("private_servers_list", { placeId, accountId, cursor }),

  robuxTransactions: (accountId: number, kind: RobuxKind) => invoke<RobuxTransaction[]>("robux_transactions", { accountId, kind }),
  robuxTotals: (accountId: number) => invoke<RobuxTotals>("robux_totals", { accountId }),
  playtimeDays: () => invoke<PlaytimeDay[]>("playtime_days"),
  crashesExport: (path: string) => invoke<void>("crashes_export", { path }),
  activityExport: (path: string) => invoke<void>("activity_export", { path }),
  playtimeExport: (path: string) => invoke<void>("playtime_export", { path }),

  groupsList: () => invoke<Group[]>("groups_list"),
  groupSave: (input: GroupInput) => invoke<Group>("group_save", { input }),
  groupRemove: (id: number) => invoke<void>("group_remove", { id }),
  groupClearOverrides: (id: number) => invoke<number>("group_clear_overrides", { id }),

  performanceProfile: (previewFps: number) => invoke<string>("performance_profile", { previewFps }),
  performanceExport: (path: string, previewFps: number) => invoke<void>("performance_export", { path, previewFps }),
  performanceRead: (path: string) => invoke<Profile>("performance_read", { path }),
  performanceParse: (text: string) => invoke<Profile>("performance_parse", { text }),
  gameRules: () => invoke<GameRule[]>("game_rules"),
  gameRuleSet: (target: LaunchTarget, profile: Profile) => invoke<GameRule>("game_rule_set", { target, profile }),
  gameRuleRemove: (universeId: number) => invoke<void>("game_rule_remove", { universeId }),
  performanceBenchmark: (target?: number, preset?: string) => invoke<Benchmark>("performance_benchmark", { target, preset }),
  performanceSpecs: () => invoke<Specs>("performance_specs"),
  performanceInsights: () => invoke<Insight[]>("performance_insights"),
  insightDismiss: (key: string) => invoke<void>("insight_dismiss", { key }),
  gpuAdapters: () => invoke<GpuAdapter[]>("gpu_adapters"),
  osChecks: () => invoke<OsCheck[]>("os_checks"),
  osFix: (id: OsCheckId, undo: boolean) => invoke<OsCheck[]>("os_fix", { id, undo }),
  backupExport: (path: string, password: string, currentPassword?: string) =>
    invoke<number>("backup_export", { path, password, currentPassword }),
  backupImport: (path: string, password: string, onConflict: ConflictPolicy, settings: boolean) =>
    invoke<ImportReport>("backup_import", { path, password, onConflict, settings }),
  configExport: (path: string) => invoke<ConfigCounts>("config_export", { path }),
  configPreview: (path: string) => invoke<ConfigDiff>("config_preview", { path }),
  configImport: (path: string, settings: boolean) => invoke<ImportReport>("config_import", { path, settings }),
  autoBackupStatus: () => invoke<AutoBackupStatus>("auto_backup_status"),
  autoBackupSet: (folder: string, everyDays: number, keep: number, password?: string, currentPassword?: string) =>
    invoke<AutoBackupStatus>("auto_backup_set", { folder, everyDays, keep, password, currentPassword }),
  autoBackupRun: () => invoke<AutoBackupStatus>("auto_backup_run"),
  autoBackupTest: () => invoke<BackupCounts>("auto_backup_test"),

  robloxClient: () => invoke<RobloxClient>("roblox_client"),
  robloxInstall: () => invoke<RobloxClient>("roblox_install"),
  robloxLaunchers: () => invoke<RobloxLauncher[]>("roblox_launchers"),
  robloxLauncherSet: (path: string) => invoke<RobloxLauncher[]>("roblox_launcher_set", { path }),
  news: () => invoke<News>("news"),
  extras: () => invoke<Extras>("extras"),
  onlinePing: () => invoke<Online | null>("online_ping"),
  selfUpdateStatus: () => invoke<AppUpdate>("self_update_status"),
  selfUpdateCheck: () => invoke<AppUpdate>("self_update_check"),
  selfUpdateInstall: () => invoke<void>("self_update_install"),
  qaStatus: (check = false) => invoke<QaStatus>("qa_status", { check }),
  qaSignIn: () => invoke<void>("qa_sign_in"),
  qaCodeStart: (name: string) => invoke<QaCode>("qa_code_start", { name }),
  qaCodeFinish: () => invoke<void>("qa_code_finish"),
  qaSignOut: () => invoke<QaStatus>("qa_sign_out"),
  qaBackToStable: (startFresh: boolean) => invoke<void>("qa_back_to_stable", { startFresh }),
  dataDirInfo: () => invoke<DataDir>("data_dir_info"),
  dataDirOpen: () => invoke<void>("data_dir_open"),
  dataDirMove: (path: string) => invoke<void>("data_dir_move", { path }),
  logsOpen: () => invoke<void>("logs_open"),
  debugTail: (lines: number) => invoke<string[]>("debug_tail", { lines }),
  backgroundSet: (path: string) => invoke<void>("background_set", { path }),
  backgroundClear: () => invoke<void>("background_clear"),
  backgroundGet: () => invoke<ArrayBuffer>("background_get"),
  logsClean: () => invoke<LogsCleaned>("logs_clean"),
  browserDataReset: () => invoke<boolean>("browser_data_reset"),
  mcpExe: () => invoke<string>("mcp_exe"),
  shutdownSchedule: (when: { atMs?: number; inSecs?: number }, closeClients: boolean) =>
    invoke<number | null>("shutdown_schedule", { atMs: when.atMs ?? null, inSecs: when.inSecs ?? null, closeClients }),
  shutdownCancel: () => invoke<number | null>("shutdown_cancel"),
  shutdownStatus: () => invoke<number | null>("shutdown_status"),
  closeAtSchedule: (when: { atMs?: number; inSecs?: number }) => invoke<number | null>("close_at_schedule", { atMs: when.atMs ?? null, inSecs: when.inSecs ?? null }),
  closeAtCancel: () => invoke<number | null>("close_at_cancel"),
  closeAtStatus: () => invoke<number | null>("close_at_status"),

  networkStatus: () => invoke<NetworkStatus>("network_status"),

  settingsGet: () => invoke<Settings>("settings_get"),
  settingsSet: (patch: SettingsPatch) => invoke<Settings>("settings_set", { patch }),

  platformCaps: () => invoke<PlatformCaps>("platform_caps"),
  macosPermissions: () => invoke<MacPermissions>("macos_permissions"),
  macosRequestPermission: (kind: "screenRecording" | "accessibility") =>
    invoke<MacPermissions>("macos_request_permission", { kind }),

  remoteStatus: () => invoke<RemoteStatus>("remote_status"),
  remotePairStart: () => invoke<RemotePairSession>("remote_pair_start"),
  remotePairCancel: () => invoke<void>("remote_pair_cancel"),
  remotePairApprove: (viewerId: string, approve: boolean, role: RemoteRole, sas: string | null) =>
    invoke<void>("remote_pair_approve", { viewerId, approve, role, sas }),
  remoteDeviceRevoke: (deviceId: string) => invoke<void>("remote_device_revoke", { deviceId }),
  remoteDeviceUpdate: (deviceId: string, label?: string, role?: RemoteRole) =>
    invoke<void>("remote_device_update", { deviceId, label, role }),
  remoteSetPaused: (paused: boolean) => invoke<void>("remote_set_paused", { paused }),
  remotePushTest: (deviceId: string) => invoke<void>("remote_push_test", { deviceId }),
};

export const events = {
  onAccountsChanged: (f: () => void): Promise<UnlistenFn> => listen("accounts://changed", f),
  onVaultLocked: (f: () => void): Promise<UnlistenFn> => listen("vault://locked", f),
  onInstancesChanged: (f: () => void): Promise<UnlistenFn> => listen("instances://changed", f),
  onNotice: (f: (n: Notice) => void): Promise<UnlistenFn> => listen<Notice>("app://notice", (e) => f(e.payload)),
  onSettingsChanged: (f: () => void): Promise<UnlistenFn> => listen("settings://changed", f),
  onCloseAt: (f: () => void): Promise<UnlistenFn> => listen("app://close-at", f),
  onPlayAgain: (f: () => void): Promise<UnlistenFn> => listen("app://play-again", f),
  onCloseAsk: (f: () => void): Promise<UnlistenFn> => listen("app://close-ask", f),
  onAway: (f: () => void): Promise<UnlistenFn> => listen("app://away", f),
  onOpenLink: (f: () => void): Promise<UnlistenFn> => listen("app://open-link", f),
  onLog: (f: (r: LogRecord) => void): Promise<UnlistenFn> => listen<LogRecord>("log://log", (e) => f(e.payload)),
  onBulkProgress: (f: (p: BulkProgress) => void): Promise<UnlistenFn> => listen<BulkProgress>("bulk://progress", (e) => f(e.payload)),
  onRobloxClient: (f: (c: RobloxClient) => void): Promise<UnlistenFn> => listen<RobloxClient>("roblox://client", (e) => f(e.payload)),
  onAppUpdate: (f: (u: AppUpdate) => void): Promise<UnlistenFn> => listen<AppUpdate>("app://update", (e) => f(e.payload)),
  onQa: (f: (q: QaStatus) => void): Promise<UnlistenFn> => listen<QaStatus>("app://qa", (e) => f(e.payload)),
  onQaFailed: (f: (message: string) => void): Promise<UnlistenFn> => listen<string>("app://qa-failed", (e) => f(e.payload)),
  onQaSwitching: (f: () => void): Promise<UnlistenFn> => listen("app://qa-switching", f),
  onRobloxInstall: (f: (p: InstallProgress) => void): Promise<UnlistenFn> => listen<InstallProgress>("roblox://install", (e) => f(e.payload)),
  onNetwork: (f: (n: NetworkStatus) => void): Promise<UnlistenFn> => listen<NetworkStatus>("app://network", (e) => f(e.payload)),
  onRemoteChanged: (f: () => void): Promise<UnlistenFn> => listen("remote://changed", f),
  onTunerChanged: (f: () => void): Promise<UnlistenFn> => listen("tuner://changed", f),
  onBenchChanged: (f: () => void): Promise<UnlistenFn> => listen("bench://changed", f),
  onTunerCosts: (f: () => void): Promise<UnlistenFn> => listen("tuner://costs", f),
  onRemotePairing: (f: (e: { outcome: "paired" | "left" | "expired"; label?: string }) => void): Promise<UnlistenFn> =>
    listen<{ outcome: "paired" | "left" | "expired"; label?: string }>("remote://pairing", (e) => f(e.payload)),
};
