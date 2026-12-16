import { useEffect, useSyncExternalStore, type Dispatch, type SetStateAction } from "react";
import { api, asError, type AccountSummary, type BulkProgress, type BulkStage, type Instance, type LaunchInfo, type LaunchTarget, type MultiInstanceStatus, type SameServer, type Settings } from "../../api";
import { dismissBulk, qk, queryClient, useBulk, useInstances, useRunAccounts } from "../../data";
import { fmtNum, t, type Key } from "../../i18n";
import { signal } from "../../ui/signal";
import { readStored, writeStored } from "../../ui/stored";
import { friendly, toast, toastError } from "../../ui/Toast";
import { accountName } from "../accounts/shared";
import { describeTarget, resolveTarget, type Draft } from "./target";

const LAST_KEY = "roalt.lastLaunchAccount";
const LAUNCH_ERRORS: Record<string, Key> = {
  cookieInvalid: "launch.err.cookieInvalid",
  challenge: "launch.err.challenge",
  notFound: "launch.err.notFound",
};

export function lastLaunchAccount() {
  return Number(readStored(LAST_KEY)) || null;
}
const remember = (id: number) => writeStored(LAST_KEY, String(id));

export function launchBlocked(several: boolean, multi: MultiInstanceStatus | undefined, batch: BulkProgress | null | undefined) {
  if (batch && !batch.done) return t("launch.batchRunning");
  if (several && multi && !multi.active) return (multi.enabled && multi.message) || t("launch.needMulti");
  return null;
}

function launched(a: AccountSummary, info: LaunchInfo) {
  remember(a.id);
  toast(t(info.viaBootstrapper ? "launch.launchedViaBootstrapper" : "launch.launched", { name: accountName(a) }));
  if (info.warning) toast(info.warning, "error");
}

const failText = (e: unknown) => {
  const err = asError(e);
  const text = LAUNCH_ERRORS[err.kind] ? t(LAUNCH_ERRORS[err.kind]) : friendly(err);
  return err.hint ? `${text} ${err.hint}` : text;
};

function launchFailed(e: unknown) {
  if (asError(e).kind !== "cancelled") toast(failText(e), "error");
}

export type Where = LaunchTarget | { draft: Draft; setDraft: Dispatch<SetStateAction<Draft>> };

type Row = { accountId: number; userId: number; stage: BulkStage; at: number | null; instanceId: string | null };
type Local = { id: string; rows: Row[]; target: LaunchTarget | null; running: boolean; stopped: string | null; cancel: boolean };
type State = { step: string | null; fps: number; local: Local | null; cancelling: string | null; arriving: boolean };

let state: State = { step: null, fps: 0, local: null, cancelling: null, arriving: false };
const { subscribe, notify } = signal();
function set(patch: Partial<State>) {
  state = { ...state, ...patch };
  notify();
}

let gen = 0;
let seq = 0;

function patchLocal(id: string, f: (l: Local) => Partial<Local>) {
  const l = state.local;
  if (l?.id === id) set({ local: { ...l, ...f(l) } });
}
const setRow = (id: string, n: number, patch: Partial<Row>) =>
  patchLocal(id, (l) => ({ rows: l.rows.map((r, i) => (i === n ? { ...r, ...patch } : r)) }));
const stopRest = (id: string, from: number, stopped: string | null) =>
  patchLocal(id, (l) => ({ stopped, rows: l.rows.map((r, i) => (i >= from && r.stage.kind === "queued" ? { ...r, stage: { kind: "cancelled" } } : r)) }));
const clearLocal = (id: string) => state.local?.id === id && set({ local: null });
const bulk = () => queryClient.getQueryData<BulkProgress | null>(qk.bulk);

type Job = { account: AccountSummary; where: Where; fpsCap?: number | null; moveFrom?: string };

async function runLocal(jobs: Job[]): Promise<boolean> {
  if (state.step !== null || !jobs.length) return false;
  const g = gen;
  const current = () => g === gen;
  const step = (s: string | null) => current() && set({ step: s });
  const id = `local:${++seq}`;
  let started = false;
  const p = bulk();
  if (p?.done) dismissBulk(queryClient, p.batchId);
  const only = jobs.length === 1 && !("draft" in jobs[0].where) ? (jobs[0].where as LaunchTarget) : null;
  set({
    step: t("launch.step.ticket"),
    cancelling: null,
    local: { id, target: only, running: true, stopped: null, cancel: false, rows: jobs.map(({ account: a }) => ({ accountId: a.id, userId: a.userId, stage: { kind: "queued" }, at: null, instanceId: null })) },
  });
  try {
    for (const [n, { account: a, where, fpsCap, moveFrom }] of jobs.entries()) {
      if (!current()) return started;
      const running = bulk();
      const busy = !!running && !running.done;
      const list = queryClient.getQueryData<AccountSummary[]>(qk.accounts);
      const gone = !!list && !list.some((x) => x.id === a.id && x.userId === a.userId);
      if (state.local?.id !== id || state.local.cancel || busy || gone) {
        if (busy) toast(t("launch.batchRunning"), "error");
        stopRest(id, n, busy ? t("launch.batchRunning") : null);
        return started;
      }
      setRow(id, n, { stage: { kind: "ticket" } });
      step(t("launch.step.ticket"));
      let asked = false;
      let timer = 0;
      try {
        const target = "draft" in where ? await resolveTarget(where.draft, where.setDraft, (name) => step(t("launch.step.lookup", { name }))) : where;
        if (!current()) return started;
        asked = true;
        if (jobs.length === 1) patchLocal(id, () => ({ target }));
        step(t("launch.step.ticket"));
        timer = window.setTimeout(() => step(t("launch.step.starting")), 800);
        // Roblox's bootstrapper changes the pid.
        setRow(id, n, { at: Date.now() });
        const info = moveFrom ? await api.instanceMove(moveFrom, target, fpsCap) : await api.launch(a.id, target, fpsCap);
        started = true;
        if (!current()) return started;
        launched(a, info);
        setRow(id, n, { stage: { kind: "starting" } });
      } catch (e) {
        if (!current()) return started;
        launchFailed(e);
        const { kind } = asError(e);
        const refused = asked && kind === "invalid";
        setRow(id, n, { stage: kind === "cancelled" ? { kind: "cancelled" } : { kind: "failed", message: failText(e) } });
        if (refused || kind === "cancelled" || kind === "locked") {
          stopRest(id, n + 1, kind === "cancelled" ? null : failText(e));
          return started;
        }
      } finally {
        clearTimeout(timer);
      }
    }
  } finally {
    if (current()) {
      patchLocal(id, () => ({ running: false, cancel: false }));
      step(null);
    }
  }
  return started;
}

export const launchOne = (account: AccountSummary, where: Where, fpsCap?: number | null, moveFrom?: string) => runLocal([{ account, where, fpsCap, moveFrom }]);

export const launchEach = (list: Job[]) => runLocal(list);

export async function launchSame(accounts: AccountSummary[], where: Where, opts: { sameServer?: SameServer; fpsCap?: number | null } = {}): Promise<boolean> {
  if (state.step !== null || !accounts.length) return false;
  const g = gen;
  const step = (s: string | null) => g === gen && set({ step: s });
  step(t("launch.step.batch"));
  try {
    const target = "draft" in where ? await resolveTarget(where.draft, where.setDraft, (name) => step(t("launch.step.lookup", { name }))) : where;
    if (g !== gen) return false;
    step(t("launch.step.batch"));
    const delayMs = queryClient.getQueryData<Settings>(qk.settings)?.launchDelayMs ?? 6000;
    const batchId = await api.bulkLaunch({ accountIds: accounts.map((a) => a.id), target, delayMs, sameServer: opts.sameServer ?? "off", fpsCap: opts.fpsCap || null });
    if (g !== gen) return true;
    const now = bulk()?.batchId === batchId ? null : await api.bulkCurrent().catch(() => null);
    if (g !== gen) return true;
    if (now?.batchId === batchId && bulk()?.batchId !== batchId) queryClient.setQueryData(qk.bulk, now);
    set({ local: null });
    return true;
  } catch (e) {
    if (g === gen) launchFailed(e);
    return false;
  } finally {
    step(null);
  }
}

export const useLaunchStep = () => useSyncExternalStore(subscribe, () => state.step);
export const launchStep = () => state.step;

export const sessionFps = () => state.fps;
export const setSessionFps = (fps: number) => set({ fps });
export const useSessionFps = (): [number, (fps: number) => void] => [useSyncExternalStore(subscribe, () => state.fps), setSessionFps];

export function holdIsland(on: boolean) {
  if (state.arriving !== on) set({ arriving: on });
}

export function resetLaunches() {
  gen++;
  set({ step: null, fps: 0, local: null, cancelling: null, arriving: false });
}

export type LaunchRow = {
  accountId: number;
  userId: number;
  account: AccountSummary | undefined;
  stage: BulkStage;
  instanceId: string | null;
  job: string | null;
};
export type LaunchActivity = {
  id: string;
  kind: "batch" | "local";
  title: string;
  summary: string;
  rows: LaunchRow[];
  ok: number;
  failed: number;
  done: boolean;
  stopped: string | null;
  note: string | null;
  rest: number[];
  current: LaunchRow | null;
  cancelling: boolean;
  cancel: () => void;
  dismiss: () => void;
};

function stageOf(i: Instance, allowDisconnect: boolean): BulkStage {
  if (i.signInProblem) return { kind: "failed", message: i.note ?? "" };
  switch (i.state) {
    case "starting":
    case "joining":
    case "inGame":
      return { kind: i.state };
    case "disconnected":
      return allowDisconnect ? { kind: "done" } : { kind: "failed", message: i.note ?? t("launch.batch.disconnected") };
    case "exited":
      return { kind: "failed", message: i.note ?? t("launch.batch.closed") };
  }
}

const isIn = (s: BulkStage) => s.kind === "inGame" || s.kind === "done";
const UNDER_WAY = new Set<BulkStage["kind"]>(["ticket", "starting", "joining"]);
const shown = (p: BulkProgress | null | undefined, here: boolean) => (p && (!p.done || !here) ? p : null);

export const launchActivityId = () => shown(bulk(), !!state.local)?.batchId ?? state.local?.id ?? null;
export function useLaunchActivityId() {
  const local = useSyncExternalStore(subscribe, () => state.local?.id ?? null);
  return shown(useBulk().data, local !== null)?.batchId ?? local;
}

export function useLaunchActivity(): LaunchActivity | null {
  const local = useSyncExternalStore(subscribe, () => state.local);
  const arriving = useSyncExternalStore(subscribe, () => state.arriving);
  const cancelling = useSyncExternalStore(subscribe, () => state.cancelling);
  const p = useBulk().data;
  const instances = useInstances().data;
  const accounts = useRunAccounts();
  const batch = shown(p, !!local);
  const byId = new Map(accounts?.map((a) => [a.id, a]));
  const own = (r: { accountId: number; userId: number }) => {
    const a = byId.get(r.accountId);
    return a && a.userId === r.userId ? a : undefined;
  };
  const live = new Map(instances?.map((i) => [i.id, i]));
  const closed: BulkStage = { kind: "failed", message: t("launch.batch.closed") };

  const rows: LaunchRow[] = batch
    ? batch.items.map((item) => {
        const inst = item.instanceId ? live.get(item.instanceId) : undefined;
        const started = item.stage.kind === "starting" || item.stage.kind === "joining" || item.stage.kind === "inGame";
        const stage = inst ? stageOf(inst, own(item)?.allowDisconnect ?? false) : started && batch.done && instances && item.instanceId ? closed : item.stage;
        return { accountId: item.accountId, userId: item.userId, account: own(item), stage, instanceId: item.instanceId, job: inst?.jobId ?? null };
      })
    : (local?.rows ?? []).map((r) => {
        const inst = r.instanceId
          ? live.get(r.instanceId)
          : r.stage.kind === "starting" && r.at !== null
            ? instances?.filter((i) => i.accountId === r.accountId && i.startedAt >= r.at! - 1000).sort((x, y) => x.startedAt - y.startedAt)[0]
            : undefined;
        const stage = inst ? stageOf(inst, own(r)?.allowDisconnect ?? false) : r.instanceId && instances ? closed : r.stage;
        return { accountId: r.accountId, userId: r.userId, account: own(r), stage, instanceId: inst?.id ?? r.instanceId, job: inst?.jobId ?? null };
      });

  const found = !batch && local ? rows.map((r, n) => (r.instanceId && !local.rows[n].instanceId ? n : -1)).filter((n) => n >= 0) : [];
  const foundKey = found.join();
  useEffect(() => {
    if (local) for (const n of found) if (!state.local?.rows[n]?.instanceId) setRow(local.id, n, { instanceId: rows[n].instanceId });
  }, [foundKey]);

  const stale = p && !p.done && local && !local.running ? local.id : null;
  useEffect(() => {
    if (stale) clearLocal(stale);
  }, [stale]);

  const settled = !batch && !!local && !local.running && rows.length > 0 && rows.every((r) => isIn(r.stage)) ? local.id : null;
  useEffect(() => {
    if (!settled) return;
    const timer = setTimeout(() => clearLocal(settled), 4000);
    return () => clearTimeout(timer);
  }, [settled]);

  if (arriving || (!batch && !local)) return null;
  const target = batch ? batch.target : local!.target;
  const look = target && describeTarget(target);
  const several = !!batch || rows.length > 1;
  const summary = batch
    ? [look!.kind, batch.sameServer === "pickFirst" ? t("launch.batch.sameServer") : batch.sameServer === "followFirst" ? t("launch.batch.followingFirst") : batch.sameServer === "off" ? null : t("launch.batch.spread"), t("settings.durSeconds", { s: fmtNum(batch.delayMs / 1000) })]
        .filter(Boolean)
        .join(" · ")
    : rows.length === 1 && look ? look.detail : "";
  return {
    id: batch ? batch.batchId : local!.id,
    kind: batch ? "batch" : "local",
    title: several ? t("launch.batch.label") : (look?.kind ?? t("common.launch")),
    summary,
    rows,
    ok: rows.filter((r) => isIn(r.stage)).length,
    failed: rows.filter((r) => r.stage.kind === "failed").length,
    done: batch ? batch.done : !local!.running,
    stopped: batch ? batch.stopped : local!.stopped,
    note: batch ? batch.note : null,
    rest: rows.filter((r) => (r.stage.kind === "cancelled" || (r.stage.kind === "failed" && !r.instanceId)) && r.account?.status === "valid").map((r) => r.accountId),
    current: rows.find((r) => UNDER_WAY.has(r.stage.kind)) ?? rows.find((r) => r.stage.kind === "queued") ?? null,
    cancelling: batch ? cancelling === batch.batchId : local!.cancel,
    cancel: () => {
      if (!batch) return local && patchLocal(local.id, () => ({ cancel: true }));
      const id = batch.batchId;
      set({ cancelling: id });
      api.bulkCancel(id).catch((e) => {
        if (state.cancelling === id) set({ cancelling: null });
        toastError(e);
      });
    },
    dismiss: () => {
      if (batch) dismissBulk(queryClient, batch.batchId);
      set({ local: null });
    },
  };
}
