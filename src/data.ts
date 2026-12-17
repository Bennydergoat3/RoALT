import { useCallback, useEffect, useMemo, useSyncExternalStore } from "react";
import { focusManager, MutationCache, QueryClient, type FetchQueryOptions, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, type AccountInfo, type AccountPatch, type AccountPresence, type AccountSummary, type AccountValue, type Favourite, type Group, type Headshot, type PlatformCaps, type Settings, type SettingsPatch } from "./api";
import { getCachedCaps, setCachedCaps } from "./app/platform";
import type { Online } from "./bindings/Online";
import type { TunerStatus } from "./bindings/TunerStatus";
import type { View } from "./app/navigation";
import { maskAccount } from "./features/accounts/mask";
import { toastError, toastUndo } from "./ui/Toast";
import { hiddenOf, hold, subscribeHidden, type HiddenKind } from "./ui/undoStore";
import { t } from "./i18n";

export const qk = {
  vault: ["vault"],
  settings: ["settings"],
  accounts: ["accounts"],
  groups: ["groups"],
  headshots: ["headshots"],
  presence: ["presence"],
  info: (id: number) => ["info", id],
  favourites: ["favourites"],
  gameRules: ["gameRules"],
  osChecks: ["osChecks"],
  join: ["join"],
  instances: ["instances"],
  outage: ["outage"],
  away: ["away"],
  preflight: ["preflight"],
  multi: ["multi"],
  crashes: ["crashes"],
  activity: ["activity"],
  securityEvents: ["securityEvents"],
  serverHistory: (id: number) => ["serverHistory", id] as const,
  metrics: ["metrics"],
  system: ["system"],
  own: ["own"],
  selfHash: ["selfHash"],
  networkLedger: ["networkLedger"],
  bandwidth: ["bandwidth"],
  frameTiming: ["frameTiming"],
  tuner: ["tuner"],
  bench: ["bench"],
  tunerLog: ["tuner", "log"],
  discord: ["discord"],
  bulk: ["bulk"],
  game: (placeId: number | null) => ["game", placeId],
  gameStats: (universeId: number) => ["gameStats", universeId],
  player: (userId: number) => ["player", userId],
  playerValue: (accountId: number, userId: number) => ["playerValue", accountId, userId],
  values: ["value"],
  market: ["market"],
  mods: ["mods"],
  robux: (accountId: number, kind: string) => ["robux", accountId, kind],
  robuxTotals: (accountId: number) => ["robuxTotals", accountId],
  value: (id: number) => ["value", id],
  servers: ["servers"],
  privateServers: ["privateServers"],
  client: ["client"],
  monitors: ["monitors"],
  gpuAdapters: ["gpuAdapters"],
  appUpdate: ["appUpdate"],
  qa: ["qa"],
  dataDir: ["dataDir"],
  autoBackup: ["autoBackup"],
  shutdown: ["shutdown"],
  closeAt: ["closeAt"],
  background: ["background"],
  network: ["network"],
  remote: ["remote"],
  news: ["news"],
  extras: ["extras"],
  online: ["online"],
  platform: ["platform"],
  macPermissions: ["macPermissions"],
} as const;

export const queryClient = new QueryClient({
  defaultOptions: { queries: { staleTime: Infinity, retry: false, refetchOnWindowFocus: false } },
  mutationCache: new MutationCache({
    onError: (e, _vars, _res, m) => {
      if (!m.meta?.quiet) toastError(e);
    },
  }),
});

const useHidden = (kind: HiddenKind) => useSyncExternalStore(subscribeHidden, () => hiddenOf(kind));
const shown = <T extends { id: number; sortOrder: number }>(list: T[], hidden: ReadonlySet<number>) =>
  list.filter((x) => !hidden.has(x.id)).sort((a, b) => a.sortOrder - b.sortOrder);
const useShown = <T extends { id: number; sortOrder: number }>(kind: HiddenKind) => {
  const hidden = useHidden(kind);
  return useCallback((list: T[]) => shown(list, hidden), [hidden]);
};

export const removeLater = (kind: HiddenKind, ids: readonly number[], text: string, commit: () => Promise<unknown>) =>
  hold(kind, ids, commit, (undo, gone) => toastUndo(text, undo, gone), toastError);

export const useVault = () => useQuery({ queryKey: qk.vault, queryFn: api.vaultStatus });
export const useSettings = () => useQuery({ queryKey: qk.settings, queryFn: api.settingsGet });
export const useQaStatus = (enabled = true) => useQuery({ queryKey: qk.qa, queryFn: () => api.qaStatus(), enabled });
const platformQuery = queryOptions({
  queryKey: qk.platform,
  queryFn: async () => {
    const caps = await api.platformCaps();
    setCachedCaps(caps);
    return caps;
  },
  staleTime: Infinity,
});
export function usePlatformCaps(): PlatformCaps {
  return useQuery(platformQuery).data ?? getCachedCaps();
}
export function useMacPermissions(enabled = true) {
  return useQuery({
    queryKey: qk.macPermissions,
    queryFn: api.macosPermissions,
    enabled,
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}
const remoteQuery = queryOptions({ queryKey: qk.remote, queryFn: api.remoteStatus });
export const useRemote = () => useQuery(remoteQuery);
const mainFirst = (list: AccountSummary[], hidden: ReadonlySet<number>) =>
  shown(list, hidden).sort((a, b) => Number(b.main) - Number(a.main));
const accountLabel = (id: number) => t("dashboard.account", { id });
const masked = (l: AccountSummary[]) => l.map((a) => maskAccount(a, a.alias, accountLabel(a.id)));
export function shownAccounts(qc: QueryClient) {
  const list = qc.getQueryData<AccountSummary[]>(qk.accounts) ?? [];
  return qc.getQueryData<Settings>(qk.settings)?.streamerMode ? masked(list) : list;
}
export function useAccounts() {
  const s = useSettings().data;
  const streamer = s?.streamerMode ?? false;
  const lang = s?.language;
  const hidden = useHidden("accounts");
  const select = useCallback(
    (l: AccountSummary[]) => (streamer ? masked(mainFirst(l, hidden)) : mainFirst(l, hidden)),
    [streamer, lang, hidden],
  );
  return useQuery({ queryKey: qk.accounts, queryFn: api.accountsList, select });
}
export const useGroups = () => useQuery({ queryKey: qk.groups, queryFn: api.groupsList, select: useShown<Group>("groups") });

export function withGroupDefaults(a: AccountSummary, groups: Group[]): AccountSummary {
  const mine = groups.filter((g) => a.groupIds.includes(g.id)).sort((x, y) => x.sortOrder - y.sortOrder || x.id - y.id);
  const first = <T,>(of: (d: Group["defaults"]) => T | null): T | null => {
    for (const g of mine) {
      const v = of(g.defaults);
      if (v !== null) return v;
    }
    return null;
  };
  return {
    ...a,
    fullQuality: a.fullQuality || first((x) => x.fullQuality) === true,
    discordMuted: a.discordMuted || first((x) => x.discordMuted) === true,
    allowDisconnect: a.allowDisconnect || first((x) => x.allowDisconnect) === true,
    rejoinSameServer: a.rejoinSameServer || first((x) => x.rejoinSameServer) === true,
    fpsCap: a.fpsCap ?? first((x) => x.fpsCap),
    launchArgs: a.launchArgs ?? first((x) => x.launchArgs),
    clientLimits: a.clientLimits ?? first((x) => x.client),
  };
}

export function useRunAccounts() {
  const accounts = useAccounts().data;
  const groups = useGroups().data;
  return useMemo(() => accounts?.map((a) => withGroupDefaults(a, groups ?? [])), [accounts, groups]);
}
const favouritesQuery = queryOptions({ queryKey: qk.favourites, queryFn: api.favouritesList });
export const useFavourites = () => useQuery({ ...favouritesQuery, select: useShown<Favourite>("favourites") });

export const useInstances = () =>
  useQuery({ queryKey: qk.instances, queryFn: api.instancesList, refetchInterval: 5_000, refetchIntervalInBackground: false });
const outageQuery = queryOptions({ queryKey: qk.outage, queryFn: api.relaunchOutage });
export const useOutage = () => useQuery(outageQuery);
const awayQuery = queryOptions({ queryKey: qk.away, queryFn: api.awayReport });
export const useAwayReport = () => useQuery(awayQuery);
const crashesQuery = queryOptions({ queryKey: qk.crashes, queryFn: api.crashesList });
export const useCrashes = () => useQuery(crashesQuery);
export const useActivity = () => useQuery({ queryKey: qk.activity, queryFn: api.activityList });
const USAGE_POLL_MS = 2000;
const usageKeys = [qk.metrics, qk.system, qk.own];
let usagePollers = 0;
let usageTimer = 0;
function pollUsage() {
  if (!focusManager.isFocused()) return;
  for (const queryKey of usageKeys) void queryClient.refetchQueries({ queryKey, type: "active", exact: true }, { cancelRefetch: false });
}
function useUsagePoll(enabled: boolean) {
  useEffect(() => {
    if (!enabled) return;
    if (usagePollers++ === 0) usageTimer = window.setInterval(pollUsage, USAGE_POLL_MS);
    return () => {
      if (--usagePollers === 0) clearInterval(usageTimer);
    };
  }, [enabled]);
}
export function useMetrics() {
  useUsagePoll(true);
  return useQuery({ queryKey: qk.metrics, queryFn: api.instancesMetrics, staleTime: 0 });
}
export function useSystemUsage(enabled: boolean) {
  useUsagePoll(enabled);
  return useQuery({ queryKey: qk.system, queryFn: api.systemUsage, enabled, staleTime: 0 });
}
export function useOwnUsage(enabled: boolean) {
  useUsagePoll(enabled);
  return useQuery({ queryKey: qk.own, queryFn: api.ownUsage, enabled, staleTime: 0 });
}
const tunerQuery = queryOptions({
  queryKey: qk.tuner,
  queryFn: api.tunerStatus,
  staleTime: 0,
  refetchInterval: 2000,
  refetchIntervalInBackground: false,
  refetchOnWindowFocus: true,
});
export const useTuner = () => useQuery(tunerQuery);
export const useTunerPick = <T,>(select: (s: TunerStatus) => T) => useQuery({ ...tunerQuery, select });
const multiQuery = queryOptions({
  queryKey: qk.multi,
  queryFn: api.multiInstanceStatus,
  refetchInterval: (q) => (q.state.status === "error" || (q.state.data?.enabled && !q.state.data.active) ? 5000 : false),
  refetchIntervalInBackground: false,
});
export const useMultiStatus = () => useQuery(multiQuery);

const networkQuery = queryOptions({ queryKey: qk.network, queryFn: api.networkStatus });
export const useNetwork = () => useQuery(networkQuery);

export function publicBlock(network: { public: boolean } | undefined, settings: { allowPublicNetworks: boolean } | undefined) {
  if (!network?.public || settings?.allowPublicNetworks !== false) return null;
  return t("app.publicBlocked");
}

export const useGame = (placeId: number | null) =>
  useQuery({ queryKey: qk.game(placeId ?? 0), queryFn: () => api.gameInfo(placeId!), enabled: placeId !== null, staleTime: 10 * 60_000, retry: false });

export const useNews = (enabled: boolean) => useQuery({ queryKey: qk.news, queryFn: api.news, enabled, staleTime: 30 * 60_000, refetchInterval: 30 * 60_000 });

export const useExtras = (enabled: boolean) => useQuery({ queryKey: qk.extras, queryFn: api.extras, enabled, staleTime: 6 * 3_600_000 });

const pingGap = (q: { state: { data: Online | null | undefined } }) => Math.min(3600, Math.max(60, q.state.data?.every ?? 300)) * 1000;

export const useOnline = (enabled: boolean) =>
  useQuery({ queryKey: qk.online, queryFn: api.onlinePing, enabled, staleTime: pingGap, refetchInterval: pingGap, refetchIntervalInBackground: true });

const clientQuery = queryOptions({ queryKey: qk.client, queryFn: api.robloxClient });
export const useRobloxClient = () => useQuery(clientQuery);
export const useSecurityEvents = () => useQuery({ queryKey: qk.securityEvents, queryFn: api.securityEvents, staleTime: 0 });
export const useGpuAdapters = () => useQuery({ queryKey: qk.gpuAdapters, queryFn: api.gpuAdapters });
export const useMonitors = () => useQuery({ queryKey: qk.monitors, queryFn: api.monitors, staleTime: 0 });

let dismissedBulk: string | null = null;
export function dismissBulk(qc: QueryClient, batchId: string) {
  dismissedBulk = batchId;
  qc.setQueryData(qk.bulk, null);
}
const bulkQuery = queryOptions({ queryKey: qk.bulk, queryFn: () => api.bulkCurrent().then((p) => (p && p.batchId === dismissedBulk ? null : p)) });
export const useBulk = () => useQuery(bulkQuery);

const headshots = queryOptions({ queryKey: qk.headshots, queryFn: () => api.accountsHeadshots(), staleTime: 6 * 3_600_000 });
const headshotMapCache = new WeakMap<Headshot[], Map<number, string>>();
function headshotMap(list: Headshot[]): Map<number, string> {
  let map = headshotMapCache.get(list);
  if (!map) {
    map = new Map();
    for (const h of list) map.set(h.accountId, h.url);
    headshotMapCache.set(list, map);
  }
  return map;
}
export const useHeadshot = (accountId: number) =>
  useQuery({ ...headshots, select: useCallback((list: Headshot[]) => headshotMap(list).get(accountId), [accountId]) }).data;

let bgUrl: string | null = null;
let bgStill: string | null = null;
const mayMove = (b: Uint8Array) =>
  (b[0] === 0x47 && b[1] === 0x49 && b[2] === 0x46) || (b[0] === 0x52 && b[1] === 0x49 && b[2] === 0x46 && b[3] === 0x46 && b[8] === 0x57 && b[9] === 0x45 && b[10] === 0x42 && b[11] === 0x50);
async function stillOf(blob: Blob) {
  try {
    const frame = await createImageBitmap(blob);
    const canvas = new OffscreenCanvas(frame.width, frame.height);
    canvas.getContext("2d")!.drawImage(frame, 0, 0);
    frame.close();
    return URL.createObjectURL(await canvas.convertToBlob({ type: "image/png" }));
  } catch {
    return null;
  }
}
const background = queryOptions({
  queryKey: qk.background,
  queryFn: async () => {
    const bytes = await api.backgroundGet();
    for (const u of [bgUrl, bgStill]) if (u) URL.revokeObjectURL(u);
    const blob = bytes.byteLength ? new Blob([bytes]) : null;
    bgUrl = blob && URL.createObjectURL(blob);
    bgStill = blob && mayMove(new Uint8Array(bytes, 0, Math.min(12, bytes.byteLength))) ? await stillOf(blob) : null;
    return { url: bgUrl, still: bgStill };
  },
});
export const useBackgroundUrl = (enabled = true) => useQuery({ ...background, enabled }).data?.url ?? null;
export const useBackgroundStill = (enabled = true) => useQuery({ ...background, enabled }).data?.still ?? null;

const byAccount = (list: AccountPresence[]) => new Map(list.map((p) => [p.accountId, p.presence]));
export const usePresence = (ids: number[]) =>
  useQuery({
    queryKey: [...qk.presence, ids],
    queryFn: () => api.accountsPresence(ids),
    select: byAccount,
    enabled: ids.length > 0,
    staleTime: 60_000,
    refetchInterval: 60_000,
    refetchIntervalInBackground: false,
    placeholderData: (prev) => prev,
  });

export function useAccountInfo(id: number) {
  const qc = useQueryClient();
  const s = useSettings().data;
  const streamer = s?.streamerMode ?? false;
  const lang = s?.language;
  const alias = useAccounts().data?.find((a) => a.id === id)?.alias ?? "";
  const select = useCallback((d: AccountInfo) => (streamer ? maskAccount(d, alias, accountLabel(id)) : d), [streamer, alias, id, lang]);
  const lastCached = useQuery({
    queryKey: [...qk.info(id), "cached"],
    queryFn: () => api.accountInfoCached(id),
    enabled: qc.getQueryData(qk.info(id)) === undefined,
    staleTime: 0,
  }).data;
  return useQuery({
    queryKey: qk.info(id),
    queryFn: () => api.accountInfo(id),
    select,
    placeholderData: lastCached ? () => lastCached : undefined,
    staleTime: 0,
    refetchInterval: 60_000,
    refetchIntervalInBackground: false,
  });
}

export const accountValueQuery = (id: number) => queryOptions({ queryKey: qk.value(id), queryFn: () => batchedValue(id) });

type ValueAnswer = (v: Promise<AccountValue | null>) => void;
let valuesAsked: Map<number, ValueAnswer[]> | null = null;
function batchedValue(id: number) {
  return new Promise<AccountValue | null>((answer) => {
    if (!valuesAsked) {
      valuesAsked = new Map();
      queueMicrotask(askValues);
    }
    valuesAsked.set(id, [...(valuesAsked.get(id) ?? []), answer]);
  });
}
function askValues() {
  const asked = valuesAsked!;
  valuesAsked = null;
  const found = api.accountsValues([...asked.keys()]).then((rows) => new Map(rows));
  for (const [id, answers] of asked) {
    const one = found.then((values) => (values.has(id) ? (values.get(id) ?? null) : api.accountValue(id)));
    for (const answer of answers) answer(one);
  }
}
export const useAccountValue = (id: number) => useQuery(accountValueQuery(id));

export function setAccounts(qc: ReturnType<typeof useQueryClient>, f: (list: AccountSummary[]) => AccountSummary[]) {
  qc.setQueryData<AccountSummary[]>(qk.accounts, (old) => (old ? f(old) : old));
}

export function useUpdateAccount(opts: { quiet?: boolean } = {}) {
  const qc = useQueryClient();
  return useMutation({
    meta: opts.quiet ? { quiet: true } : undefined,
    mutationFn: ({ id, patch }: { id: number; patch: AccountPatch }) => api.accountUpdate(id, patch),
    onMutate: ({ id, patch }) =>
      setAccounts(qc, (list) =>
        list.map((a) =>
          a.id === id
            ? { ...a, ...patch }
            : patch.main && a.main
              ? { ...a, main: false }
              : a,
        ),
      ),
    onSuccess: (acc) => setAccounts(qc, (list) => list.map((a) => (a.id === acc.id ? acc : a))),
    onError: () => qc.invalidateQueries({ queryKey: qk.accounts }),
  });
}

export function useSetSettings(opts: { quiet?: boolean } = {}) {
  const qc = useQueryClient();
  return useMutation({
    mutationKey: qk.settings,
    meta: opts.quiet ? { quiet: true } : undefined,
    mutationFn: (patch: SettingsPatch) => api.settingsSet(patch),
    onMutate: (patch) => qc.setQueryData<Settings>(qk.settings, (s) => (s ? { ...s, ...patch } : s)),
    onSuccess: (s) => {
      if (qc.isMutating({ mutationKey: qk.settings }) === 1) qc.setQueryData(qk.settings, s);
      qc.invalidateQueries({ queryKey: qk.vault });
    },
    onError: () => qc.invalidateQueries({ queryKey: qk.settings }),
  });
}

export function useSaveGroup() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: api.groupSave,
    onSuccess: (g: Group) =>
      qc.setQueryData<Group[]>(qk.groups, (list) => (list ? [...list.filter((x) => x.id !== g.id), g] : list)),
  });
}

export const groupColor = (g: Group) => g.color ?? "var(--fg-3)";

const discordQuery = queryOptions({ queryKey: qk.discord, queryFn: api.discordGet });
const dataDirQuery = queryOptions({ queryKey: qk.dataDir, queryFn: api.dataDirInfo });
const autoBackupQuery = queryOptions({ queryKey: qk.autoBackup, queryFn: api.autoBackupStatus });
const gameRulesQuery = queryOptions({ queryKey: qk.gameRules, queryFn: api.gameRules });
const selfHashQuery = queryOptions({ queryKey: qk.selfHash, queryFn: () => api.selfVerify(false), staleTime: Infinity });

const VIEW_QUERIES: Record<View, readonly FetchQueryOptions<any, any, any, any>[]> = {
  dashboard: [multiQuery, bulkQuery, networkQuery, outageQuery, awayQuery, crashesQuery, favouritesQuery, clientQuery, headshots],
  accounts: [headshots, multiQuery, bulkQuery],
  launch: [favouritesQuery, multiQuery, bulkQuery, clientQuery, networkQuery, headshots],
  browse: [],
  servers: [multiQuery, bulkQuery, clientQuery, networkQuery],
  monitor: [headshots],
  discord: [discordQuery],
  mods: [],
  crashes: [crashesQuery],
  debug: [],
  settings: [remoteQuery, dataDirQuery, autoBackupQuery, gameRulesQuery, selfHashQuery],
};

export function prefetchView(qc: QueryClient, view: View): void {
  for (const q of VIEW_QUERIES[view]) void qc.prefetchQuery(q);
}
