import type { Key } from "../../i18n";
import type { IconName } from "../../ui/Icon";
import { SHORTCUTS } from "./shortcuts";

export type SettingsArea = "performance" | "launching" | "appearance" | "security" | "remote" | "developer" | "data" | "about" | "shortcuts";

export type Panel = "presets" | "bench" | "capacity" | "windows" | "share" | "gameRules" | "remote" | "keys";

export type AreaDef = { id: SettingsArea; label: Key; icon: IconName; groups: readonly { label?: Key; ids: readonly string[]; panel?: Panel }[] };

export const AREAS: readonly AreaDef[] = [
  {
    id: "performance",
    label: "performance.title",
    icon: "gauge",
    groups: [
      { label: "performance.presets", ids: ["presets", "maxAlts", "balanced", "defaults"], panel: "presets" },
      { label: "performance.bench.title", ids: ["bench"], panel: "bench" },
      { label: "performance.capacity.title", ids: ["capacity"], panel: "capacity" },
      { label: "performance.os.title", ids: ["osChecks"], panel: "windows" },
      { label: "performance.fineTune", ids: ["fpsCap", "lowGraphics", "lighterRendering", "customFlags", "gpu", "minimize", "tinyOnLaunch", "mute"] },
      { label: "performance.section.cpuMemory", ids: ["tuner", "adaptive", "fairCap", "loadShield", "spread", "trim", "memThrottle", "memRestart", "memPressureClose"] },
      { label: "performance.section.roalt", ids: ["previewFps", "frameTiming"] },
      { label: "performance.section.network", ids: ["bandwidth"] },
      { label: "performance.shareTitle", ids: ["share"], panel: "share" },
      { label: "performance.gameRules", ids: ["gameRules"], panel: "gameRules" },
    ],
  },
  {
    id: "launching",
    label: "settings.section.launching",
    icon: "rocket",
    groups: [
      { label: "settings.group.starting", ids: ["multi", "protectLogin", "launchDelay", "launchArgs", "protectMain", "windowTitles"] },
      { label: "settings.group.recovery", ids: ["autoRejoin", "autoRestart", "breaker", "restartEvery", "stuckDetect", "closeAfter", "antiAfk", "stayAwake"] },
      { label: "settings.group.stopping", ids: ["panic", "closeGrace", "shutdown", "closeAt"] },
      { label: "settings.client", ids: ["launcher", "client", "autoUpdate", "restartFleet"] },
    ],
  },
  {
    id: "appearance",
    label: "settings.section.appearance",
    icon: "palette",
    groups: [
      { label: "settings.group.look", ids: ["theme", "themes", "look", "lookShare", "accent", "corners", "background", "density", "advancedMode", "tabLayout", "language", "sounds", "motion", "seasonal"] },
      { label: "settings.group.window", ids: ["closeToTray", "skipSplash"] },
    ],
  },
  {
    id: "security",
    label: "settings.section.security",
    icon: "shield",
    groups: [{ ids: ["encryption", "masterPassword", "recoveryCode", "autoLock", "lockOnSessionLock", "clipboard", "signInWatch", "refreshSessions", "lockPurchases", "publicNetworks", "macPermissions", "streamer", "vaultActivity"] }],
  },
  { id: "remote", label: "settings.section.remote", icon: "globe", groups: [{ ids: ["remoteDashboard"], panel: "remote" }] },
  { id: "developer", label: "settings.section.developer", icon: "terminal", groups: [{ ids: ["mcp", "devApi", "relay"] }] },
  { id: "data", label: "settings.section.data", icon: "database", groups: [{ ids: ["dataFolder", "backup", "config", "autoBackup", "cache", "cleanLogs", "browserData"] }] },
  { id: "about", label: "settings.section.about", icon: "info", groups: [{ ids: ["selfUpdate", "releaseChannel", "onlineCount", "news", "showSponsor", "rolimons", "verifyCopy", "requests", "version", "replayTour", "support"] }] },
  {
    id: "shortcuts",
    label: "settings.section.shortcuts",
    icon: "keyboard",
    groups: [
      { label: "settings.group.ownKeys", ids: SHORTCUTS.map((s) => `key.${s.id}`), panel: "keys" },
      { label: "settings.group.globalKeys", ids: ["keyToggle", "keyTile", "keyMinimize", "keyNextClient", "keyPrevClient"] },
    ],
  },
];

export const ROW_IDS: readonly string[] = AREAS.flatMap((a) => a.groups.flatMap((g) => (g.panel ? [] : g.ids)));
