import type { AccountPatch, AccountSummary, JoinCandidate, LaunchTarget, Settings } from "../../api";
import type { PrivateServer } from "../../bindings/PrivateServer";

export type Game = { placeId: number; name: string; iconUrl: string | null; playing?: number };
export type Join =
  | { kind: "public" }
  | { kind: "friend"; friend: JoinCandidate | null }
  | { kind: "private"; server: PrivateServer | null; link: LaunchTarget | null }
  | { kind: "link"; target: LaunchTarget };

export type Launchable = "ok" | "playing" | "banned" | "signIn" | "check";
export function launchable(a: Pick<AccountSummary, "id" | "status" | "standing">, live: ReadonlySet<number>): Launchable {
  if (live.has(a.id)) return "playing";
  if (a.standing === "banned") return "banned";
  if (a.status === "valid") return "ok";
  return a.status === "unknown" ? "check" : "signIn";
}

export const friendPlace = (c: JoinCandidate) => c.presence.rootPlaceId ?? c.presence.placeId;
export const friendHidden = (c: JoinCandidate) => !c.presence.gameId || !c.presence.placeId;

export function friendRows(list: JoinCandidate[], placeId: number | undefined, chosen: readonly number[]): JoinCandidate[] {
  const here = (c: JoinCandidate) => Number(placeId !== undefined && friendPlace(c) === placeId);
  return list.filter((c) => c.presence.kind === "inGame" && !(c.accountId !== null && chosen.includes(c.accountId))).sort((a, b) => here(b) - here(a));
}

function friendTarget(c: JoinCandidate): LaunchTarget {
  const { placeId, gameId } = c.presence;
  return placeId && gameId ? { kind: "server", placeId, jobId: gameId } : { kind: "followUser", userId: c.userId };
}

export function joinTarget(placeId: number | undefined, join: Join): LaunchTarget | null {
  switch (join.kind) {
    case "public":
      return placeId === undefined ? null : { kind: "place", placeId, launchData: null };
    case "friend":
      return join.friend && friendTarget(join.friend);
    case "private":
      if (join.link) return join.link;
      return join.server?.accessCode && placeId !== undefined ? { kind: "privateAccess", placeId, accessCode: join.server.accessCode } : null;
    case "link":
      return join.target;
  }
}

const PRIVATE_SHARE = /^privateserver$/i;
export const isPrivateLink = (t: LaunchTarget) => t.kind === "privateLink" || t.kind === "shareLinkV2" || (t.kind === "shareLink" && /server$/i.test(t.linkType));

export function joinFrom(target: LaunchTarget): { placeId: number | null; join: Join } {
  const placeId = "placeId" in target ? target.placeId : null;
  if (target.kind === "place" && !target.launchData) return { placeId, join: { kind: "public" } };
  if (target.kind === "privateLink" || (target.kind === "shareLink" && PRIVATE_SHARE.test(target.linkType))) return { placeId, join: { kind: "private", server: null, link: target } };
  return { placeId, join: { kind: "link", target } };
}

const LINK = /^(https?:|roblox(-player)?:|www\.|(web\.)?roblox\.com)/i;
export const isLink = (text: string) => LINK.test(text.trim());
export const SEARCH_MAX = 50;
export function searchable(text: string): boolean {
  const q = text.trim();
  return q.length >= 2 && q.length <= SEARCH_MAX && !isLink(q) && !/^\d{6,}$/.test(q);
}

export type Step = 0 | 1 | 2;
export function firstMissing(chosen: number, placeId: number | undefined, join: Join): Step {
  if (!chosen) return 0;
  return placeId === undefined && joinTarget(placeId, join) === null ? 1 : 2;
}

export const rejoins = (s: Pick<Settings, "autoRejoin" | "autoRestartOnCrash">) => s.autoRejoin || s.autoRestartOnCrash;
export const relaunchesOnly = (s: Settings) => !rejoins(s) && (s.memRestartMb > 0 || s.restartEveryH > 0);

export function basicsOf(s: Settings, own: AccountSummary, run: AccountSummary) {
  return {
    lowGraphics: !run.fullQuality && (own.profile?.lowGraphics ?? s.lowGraphics),
    graphicsLocked: run.fullQuality && !own.fullQuality,
    fpsCap: own.fpsCap ?? own.profile?.fpsCap ?? run.fpsCap ?? s.fpsCap,
    mute: own.profile?.muteOnLaunch ?? s.muteOnLaunch,
    rejoin: rejoins(s) && !run.allowDisconnect,
    rejoinLocked: run.allowDisconnect && !own.allowDisconnect,
    idle: s.antiAfk.enabled && run.clientLimits?.antiAfk !== false,
  };
}
export type Basics = ReturnType<typeof basicsOf>;
export type Basic = "lowGraphics" | "fpsCap" | "mute" | "rejoin" | "idle";

export function everyone(s: Settings): Pick<Basics, Basic> {
  return { lowGraphics: s.lowGraphics, fpsCap: s.fpsCap, mute: s.muteOnLaunch, rejoin: rejoins(s), idle: s.antiAfk.enabled };
}

type Profiled = Pick<AccountSummary, "profile">;
export const fpsPatch = (a: Profiled, fps: number): AccountPatch => ({ fpsCap: fps, profile: { ...a.profile, fpsCap: fps ? undefined : 0 } });
export const graphicsPatch = (a: Profiled, lowGraphics: boolean): AccountPatch => ({ profile: { ...a.profile, lowGraphics }, ...(lowGraphics && { fullQuality: false }) });
export const clearPatch = (a: Profiled, what: "lowGraphics" | "fpsCap" | "mute"): AccountPatch =>
  what === "fpsCap"
    ? { fpsCap: 0, profile: { ...a.profile, fpsCap: undefined } }
    : what === "lowGraphics"
      ? { fullQuality: false, profile: { ...a.profile, lowGraphics: undefined } }
      : { profile: { ...a.profile, muteOnLaunch: undefined } };

export function advancedActive(s: Settings): boolean {
  return (
    s.windowLayout === "tiny" ||
    s.memRestartMb > 0 ||
    s.memThrottle.mb > 0 ||
    s.memPressureClosePct > 0 ||
    s.trimEveryMin > 0 ||
    s.restartEveryH > 0 ||
    s.closeAfterH > 0 ||
    s.bandwidthKbps > 0 ||
    s.adaptive.enabled ||
    s.autoSpread ||
    s.fairCap ||
    s.loadShield ||
    s.minimizeOnLaunch ||
    s.tinyOnLaunch ||
    s.tuner.mode === "auto" ||
    s.launchArgs !== "" ||
    Object.keys(s.customFlags).length > 0
  );
}
