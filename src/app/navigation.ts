import { useEffect } from "react";
import type { Key } from "../i18n";
import type { IconName } from "../ui/Icon";
import type { SettingsArea } from "../features/settings/areas";
import type { LaunchTarget } from "../api";

export type View = "dashboard" | "accounts" | "launch" | "browse" | "servers" | "monitor" | "discord" | "mods" | "crashes" | "debug" | "settings";

export const VIEW_NAME: Record<View, Key> = {
  dashboard: "app.nav.dashboard",
  accounts: "app.nav.accounts",
  launch: "app.nav.launch",
  browse: "app.nav.browse",
  servers: "app.nav.servers",
  monitor: "app.nav.monitor",
  discord: "app.nav.discord",
  mods: "app.nav.mods",
  crashes: "app.nav.crashes",
  debug: "app.nav.debug",
  settings: "app.nav.settings",
};

export const MAIN_SECTIONS = ["home", "play", "debug", "browse", "accounts"] as const;
export const TOOL_SECTIONS = ["servers", "monitor", "discord", "mods", "crashes"] as const;
export type Section = (typeof MAIN_SECTIONS)[number] | (typeof TOOL_SECTIONS)[number];

export const SECTION_VIEW: Record<Section, View> = {
  home: "dashboard",
  play: "launch",
  browse: "browse",
  accounts: "accounts",
  servers: "servers",
  monitor: "monitor",
  discord: "discord",
  mods: "mods",
  crashes: "crashes",
  debug: "debug",
};
export const SECTION_ICON: Record<Section, IconName> = {
  home: "home",
  play: "play",
  browse: "globe",
  accounts: "accounts",
  servers: "servers",
  monitor: "monitor",
  discord: "bell",
  mods: "palette",
  crashes: "alert",
  debug: "terminal",
};

/** By key position, so Ctrl+1 works where the digits need Shift. */
export const SHORTCUT_VIEW: Record<string, View> = {
  Digit1: "dashboard",
  Digit2: "accounts",
  Digit3: "launch",
  Digit4: "servers",
  Digit5: "settings",
  Digit6: "monitor",
  Digit7: "discord",
  Digit8: "debug",
};
export function shortcutFor(view: View) {
  const code = Object.keys(SHORTCUT_VIEW).find((c) => SHORTCUT_VIEW[c] === view);
  return code ? `Ctrl+${code.slice(5)}` : undefined;
}

export type BrowseRequest = { accountId: number; path?: string; pick?: boolean };

export type Request = { view: View; area?: SettingsArea; setting?: string; browse?: BrowseRequest; play?: LaunchTarget };
const subs = new Set<(r: Request) => void>();
export const navigate = (r: Request) => subs.forEach((f) => f(r));
export const requestNavigation = (view: View, area?: SettingsArea) => navigate({ view, area });
export const playTarget = (target: LaunchTarget) => navigate({ view: "launch", play: target });
export const browseAs = (accountId: number, path?: string, pick?: boolean) => navigate({ view: "browse", browse: { accountId, path, pick } });
export function useNavigationRequests(handle: (r: Request) => void) {
  useEffect(() => {
    subs.add(handle);
    return () => void subs.delete(handle);
  }, [handle]);
}
