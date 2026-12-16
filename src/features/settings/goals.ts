import type { Key } from "../../i18n";
import type { IconName } from "../../ui/Icon";
import { ROW_IDS, type Panel } from "./areas";

export type Goal = { id: string; icon: IconName; title: Key; say: Key; start: readonly string[]; tune: readonly string[]; links: readonly string[]; top?: readonly Panel[]; end?: readonly Panel[] };

const LISTED: readonly Goal[] = [
  {
    id: "many", icon: "accounts", title: "settings.goal.many", say: "settings.goal.manySay",
    start: ["multi", "launchDelay"], tune: ["protectLogin", "protectMain", "launchArgs", "windowTitles"], links: ["launch.windowLayout", "launch.fpsCap", "acct.main"],
  },
  {
    id: "online", icon: "refresh", title: "settings.goal.online", say: "settings.goal.onlineSay",
    start: ["autoRejoin", "autoRestart", "antiAfk"], tune: ["closeToTray", "breaker", "restartEvery", "closeAfter", "memRestart", "signInWatch", "refreshSessions", "stayAwake", "stuckDetect"], links: ["acct.bringBack", "acct.sameServer", "client.antiAfk"],
    end: ["remote"],
  },
  { id: "stop", icon: "stop", title: "settings.goal.stop", say: "settings.goal.stopSay", start: ["panic"], tune: ["closeGrace", "shutdown", "closeAt"], links: [] },
  {
    id: "roblox", icon: "rocket", title: "settings.goal.roblox", say: "settings.goal.robloxSay",
    start: ["client", "autoUpdate"], tune: ["launcher", "browserData", "cleanLogs", "restartFleet"], links: ["mods.on"],
  },
  {
    id: "lighter", icon: "gauge", title: "settings.goal.lighter", say: "settings.goal.lighterSay",
    top: ["presets", "bench", "windows"],
    start: ["fpsCap", "lowGraphics", "minimize", "mute"],
    tune: ["tuner", "lighterRendering", "customFlags", "gpu", "tinyOnLaunch", "adaptive", "fairCap", "loadShield", "spread", "trim", "memThrottle", "memPressureClose", "previewFps", "frameTiming", "bandwidth"],
    end: ["share", "gameRules"],
    links: ["ev.tuner"],
  },
  {
    id: "look", icon: "palette", title: "settings.goal.look", say: "settings.goal.lookSay",
    start: ["theme", "themes", "accent", "language"], tune: ["look", "lookShare", "corners", "background", "density", "advancedMode", "tabLayout", "sounds", "motion", "seasonal", "skipSplash"], links: [],
  },
  {
    id: "protect", icon: "shield", title: "settings.goal.protect", say: "settings.goal.protectSay",
    start: ["encryption", "masterPassword", "recoveryCode", "autoLock", "lockPurchases", "macPermissions"], tune: ["lockOnSessionLock", "clipboard", "publicNetworks", "streamer", "vaultActivity"], links: ["ev.vault"],
  },
  { id: "data", icon: "database", title: "settings.goal.data", say: "settings.goal.dataSay", start: ["backup", "autoBackup"], tune: ["config", "dataFolder", "cache"], links: [] },
  {
    id: "alerts", icon: "bell", title: "settings.goal.alerts", say: "settings.goal.alertsSay",
    start: [], tune: [], links: ["presence", "webhook", "ev.crash", "ev.disconnect", "statusSummary", "reportAt", "acct.discordMuted"],
  },
  { id: "keys", icon: "keyboard", title: "settings.goal.keys", say: "settings.goal.keysSay", start: ["keyToggle", "keyTile", "keyMinimize", "keyNextClient", "keyPrevClient"], tune: [], links: [], end: ["keys"] },
  { id: "build", icon: "terminal", title: "settings.goal.build", say: "settings.goal.buildSay", start: ["mcp"], tune: ["devApi", "relay"], links: [] },
  { id: "about", icon: "info", title: "settings.goal.about", say: "settings.goal.aboutSay", start: ["selfUpdate"], tune: ["releaseChannel", "onlineCount", "news", "showSponsor", "rolimons", "verifyCopy", "requests", "version", "replayTour", "support"], links: [] },
];

const placed = new Set(LISTED.flatMap((g) => [...g.start, ...g.tune]));
export const UNPLACED: readonly string[] = ROW_IDS.filter((id) => !placed.has(id));

export const GOALS: readonly Goal[] = LISTED.map((g, i) => (i === LISTED.length - 1 ? { ...g, tune: [...g.tune, ...UNPLACED] } : g));
