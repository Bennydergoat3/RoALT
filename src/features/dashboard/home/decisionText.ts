import type { AltTuning } from "../../../bindings/AltTuning";
import type { Cause } from "../../../bindings/Cause";
import type { CheckVerdict } from "../../../bindings/CheckVerdict";
import type { Context } from "../../../bindings/Context";
import type { DecisionKind } from "../../../bindings/DecisionKind";
import type { Exempt } from "../../../bindings/Exempt";
import type { FrameWhy } from "../../../bindings/FrameWhy";
import type { Gpu } from "../../../bindings/Gpu";
import type { RampEnd } from "../../../bindings/RampEnd";
import type { Relearn } from "../../../bindings/Relearn";
import type { RoomLimit } from "../../../bindings/RoomLimit";
import type { Signal } from "../../../bindings/Signal";
import type { Tuned } from "../../../bindings/Tuned";
import type { TunerDecision } from "../../../bindings/TunerDecision";
import type { TunerPick } from "../../../bindings/TunerPick";
import type { TunerStatus } from "../../../bindings/TunerStatus";
import type { TunerSuggestion } from "../../../bindings/TunerSuggestion";
import type { Key } from "../../../i18n";

export type Line = { key: Key; params: Record<string, string | number> };
type Name = (accountId: number | null) => string;
type Join = (names: string[]) => string;
const comma: Join = (names) => names.join(", ");
export type DecisionRow = { id: number; atMs: number; kind: DecisionKind; would: boolean; text: Line; details: Line[]; steps: number };

export const MERGE_MS = 10_000;
const HOLD: ReadonlySet<DecisionKind> = new Set<DecisionKind>(["squeeze", "tighten", "relapse"]);

const PLAIN: Record<Exclude<DecisionKind, "squeeze" | "tighten" | "ease" | "relapse" | "capRefused" | "oldCaps" | "checked" | "rampStep" | "rampDone">, Key> = {
  learned: "tuner.decision.learned",
  relearned: "tuner.decision.relearned",
  released: "tuner.decision.released",
  notAlts: "tuner.decision.notAlts",
  flapping: "tuner.decision.flapping",
  cpuOnly: "tuner.decision.cpuOnly",
  framesBack: "tuner.decision.framesBack",
  paused: "tuner.decision.paused",
  rateLimited: "tuner.decision.rateLimited",
  suggested: "tuner.decision.suggested",
  applied: "tuner.decision.applied",
};

const CAUSE: Record<Signal, Key> = {
  avg: "tuner.cause.avg",
  tail: "tuner.cause.tail",
  hitches: "tuner.cause.hitches",
  rate: "tuner.cause.rate",
  cpu: "tuner.cause.cpu",
};

const CONTEXT: Record<Context, Key> = {
  battery: "tuner.context.battery",
  mainGpuFull: "tuner.context.mainGpuFull",
  altLoading: "tuner.context.altLoading",
  game: "tuner.context.game",
};

const RELEARN: Record<Relearn, Key> = {
  power: "tuner.relearn.power",
  cap: "tuner.relearn.cap",
  version: "tuner.relearn.version",
  notAlts: "tuner.relearn.notAlts",
  shift: "tuner.relearn.shift",
  asked: "tuner.relearn.asked",
  hardware: "tuner.relearn.hardware",
};

const CHECK: Record<CheckVerdict, Key> = {
  costs: "tuner.check.costs",
  noCost: "tuner.check.noCost",
  noisy: "tuner.check.noisy",
  tooBusy: "tuner.check.tooBusy",
  fewFreezable: "tuner.check.fewFreezable",
  mainBusy: "tuner.check.mainBusy",
  fleet: "tuner.check.fleet",
  autoLaunch: "tuner.check.autoLaunch",
  stalled: "tuner.check.stalled",
  stopped: "tuner.check.stopped",
};

const RAMP_END: Record<RampEnd, Key> = {
  smooth: "tuner.ramp.smooth",
  ram: "tuner.ramp.ram",
  cpu: "tuner.ramp.cpu",
  gpu: "tuner.ramp.gpu",
  allFit: "tuner.ramp.allFit",
  refused: "tuner.ramp.refused",
  noJoin: "tuner.ramp.noJoin",
  stopped: "tuner.ramp.stopped",
  fleet: "tuner.ramp.fleet",
  autoLaunch: "tuner.ramp.autoLaunch",
  mainBusy: "tuner.ramp.mainBusy",
  stalled: "tuner.ramp.stalled",
};

export const ROOM_LIMIT: Record<RoomLimit, Key> = {
  cpu: "tuner.roomLimit.cpu",
  ram: "tuner.roomLimit.ram",
  gpu: "tuner.roomLimit.gpu",
  smooth: "tuner.roomLimit.smooth",
};

export const CLIENT_WHY: Record<Exclude<FrameWhy, "ok">, Key> = {
  noAccess: "tuner.clientWhy.noAccess",
  off: "tuner.clientWhy.off",
  noDxgi: "tuner.clientWhy.noDxgi",
  minimized: "tuner.clientWhy.minimized",
  loading: "tuner.clientWhy.loading",
  hung: "tuner.clientWhy.hung",
};

export const EXEMPT: Record<Exempt, Key> = {
  held: "dashboard.held",
  foreground: "tuner.exempt.foreground",
  fullQuality: "accounts.detail.fullQuality",
  loading: "tuner.exempt.loading",
  hung: "tuner.exempt.hung",
  manual: "tuner.exempt.manual",
  refused: "tuner.exempt.refused",
  bench: "tuner.exempt.bench",
};

const whole = (n: number) => Math.round(n);
const line = (key: Key, params: Line["params"] = {}): Line => ({ key, params });

export function decisionText(d: TunerDecision, name: Name): Line {
  const who = { name: name(d.accountId) };
  const one = d.n === 1 && d.instanceId !== null;
  const w = d.would;
  switch (d.kind) {
    case "squeeze":
      return one ? line(w ? "tuner.would.squeezeOne" : "tuner.decision.squeezeOne", who) : line(w ? "tuner.would.squeeze" : "tuner.decision.squeeze", { count: d.n });
    case "tighten":
      return one ? line("tuner.decision.tightenOne", who) : line("tuner.decision.tighten", { count: d.n });
    case "ease":
      return d.to === 0 ? line("tuner.decision.easeFree", who) : line("tuner.decision.ease", who);
    case "relapse":
      return line("tuner.decision.relapse", who);
    case "capRefused":
      return line("tuner.decision.capRefused", who);
    case "oldCaps":
      return line("tuner.decision.oldCaps", { count: d.n });
    case "released":
      return line(w ? "tuner.would.released" : PLAIN.released);
    case "checked":
      return line(CHECK[d.check?.verdict ?? "noisy"], { cost: whole(d.check?.costPct ?? 0) });
    case "rampStep":
      return line("tuner.decision.rampStep", who);
    case "rampDone":
      return line(RAMP_END[d.ramp ?? "stopped"], { n: d.n });
    default:
      return line(PLAIN[d.kind]);
  }
}

const causeLine = (c: Cause) => line(CAUSE[c.signal], { value: whole(c.value), usual: whole(c.usual) });

export function decisionDetails(d: TunerDecision, name: Name, join: Join = comma): Line[] {
  const out: Line[] = [];
  const check = d.check;
  if (d.relearn) out.push(line(RELEARN[d.relearn]));
  if (d.cause) out.push(causeLine(d.cause));
  if (d.effect) {
    const tails = { before: whole(d.effect.tailBefore), after: whole(d.effect.tailAfter) };
    out.push(check ? line("tuner.check.tails", tails) : line("tuner.effect", { ...tails, seconds: d.effect.afterS }));
  }
  if (check?.spreadPct != null) out.push(line("tuner.check.spread", { spread: whole(check.spreadPct) }));
  if (check?.unfrozen.length) out.push(line("tuner.check.unfrozen", { names: join(check.unfrozen.map(name)) }));
  if (d.pick) out.push(...pickLines(d.pick, d.kind === "rampStep"));
  if (d.context) out.push(line(CONTEXT[d.context]));
  return out;
}

/** The knobs of a pick: what a Find my limit alt `launched` with, or what new alts get. */
export function pickLines(p: TunerPick, launched = false): Line[] {
  const out: Line[] = [];
  if (p.fpsCap !== null) out.push(line(launched ? "tuner.ramp.cap" : "tuner.pick.cap", { cap: p.fpsCap }));
  if (p.gpu === "powerSaving") out.push(line(launched ? "tuner.ramp.lanePowerSaving" : "tuner.pick.lanePowerSaving"));
  if (p.gpu === "highPerformance") out.push(line(launched ? "tuner.ramp.laneHighPerformance" : "tuner.pick.laneHighPerformance"));
  return out;
}

const SAVES: Record<RoomLimit, Key> = {
  cpu: "tuner.suggest.savingCpu",
  smooth: "tuner.suggest.savingCpu",
  ram: "tuner.suggest.savingRam",
  gpu: "tuner.suggest.savingGpu",
};

/** Why a suggestion is worth it: the share of the limiting resource each alt saves, when it does, and the room with it. */
export function suggestionWhy(g: Pick<TunerSuggestion, "limit" | "savingPct" | "more">): Line[] {
  const saves = g.savingPct >= 1 ? [line(SAVES[g.limit], { pct: whole(g.savingPct) })] : [];
  return [...saves, line("tuner.suggest.room", { n: g.more })];
}

const RAMP_TAG = /^ramp:([a-zA-Z]+):(\d+)$/;
const PICK_TAG = /^pick:(\d*):([a-zA-Z]*)$/;

/** An Activity row of kind `tuned` from its detail: `ramp:<end>:<n>` or `pick:<fps cap>:<lane>`; empty when the detail is unknown. */
export function tunedActivity(detail: string | null): Line[] {
  const ramp = detail?.match(RAMP_TAG);
  if (ramp && Object.hasOwn(RAMP_END, ramp[1])) return [line(RAMP_END[ramp[1] as RampEnd], { n: Number(ramp[2]) })];
  const pick = detail?.match(PICK_TAG);
  if (!pick) return [];
  const gpu = pick[2] === "powerSaving" || pick[2] === "highPerformance" ? pick[2] : null;
  return [line("tuner.decision.applied"), ...pickLines({ fpsCap: pick[1] ? Number(pick[1]) : null, gpu })];
}

function merged(run: readonly TunerDecision[], name: Name, join: Join): DecisionRow {
  const newest = run[0];
  const oldest = run[run.length - 1];
  if (run.length === 1) return { id: newest.id, atMs: newest.atMs, kind: newest.kind, would: newest.would, text: decisionText(newest, name), details: decisionDetails(newest, name, join), steps: 1 };
  const oldestFirst = [...run].reverse();
  const lead = {
    ...oldest,
    relearn: null,
    cause: oldestFirst.find((d) => d.cause)?.cause ?? null,
    effect: run.find((d) => d.effect)?.effect ?? null,
    context: oldestFirst.find((d) => d.context)?.context ?? null,
  };
  return {
    id: oldest.id,
    atMs: newest.atMs,
    kind: oldest.kind,
    would: oldest.would,
    text: line(oldest.would ? "tuner.would.holdSteps" : "tuner.decision.holdSteps", { count: run.length }),
    details: decisionDetails(lead, name, join),
    steps: run.length,
  };
}

/** Newest-first decisions to newest-first rows. Hold steps (squeeze, tighten, relapse) with the same `would`, each within `MERGE_MS` of the next, share one row. */
export function decisionRows(list: readonly TunerDecision[], name: Name, join: Join = comma): DecisionRow[] {
  const rows: DecisionRow[] = [];
  let run: TunerDecision[] = [];
  for (const d of list) {
    const prev = run[run.length - 1];
    const joins = prev && HOLD.has(prev.kind) && HOLD.has(d.kind) && prev.would === d.would && prev.atMs - d.atMs <= MERGE_MS;
    if (prev && !joins) {
      rows.push(merged(run, name, join));
      run = [];
    }
    run.push(d);
  }
  if (run.length) rows.push(merged(run, name, join));
  return rows;
}

/** Why this alt is held back: the cause of the newest real hold step that covered it. */
export function holdCause(list: readonly TunerDecision[], instanceId: string): Line | null {
  const d = list.find((d) => HOLD.has(d.kind) && !d.would && d.cause && (d.instanceId === null || d.instanceId === instanceId));
  return d?.cause ? causeLine(d.cause) : null;
}

/** A card or Monitor tag for an alt: its hold-back (cap or eco only) or why the Tuner leaves it alone. */
export function tunedTag(tuned: Tuned | null): Line | null {
  if (!tuned) return null;
  if (tuned.level > 0) return tuned.cap === null ? line("tuner.tag.eco") : line("tuner.tag.held", { cap: tuned.cap });
  return tuned.exempt ? line(EXEMPT[tuned.exempt]) : null;
}

/** True when every alt the Tuner may hold back is measured and too light for a CPU cap to bite. */
export const ecoOnly = (alts: readonly AltTuning[]) => {
  const free = alts.filter((a) => a.exempt === null);
  return free.length > 0 && free.every((a) => a.cost !== null && a.top <= 1);
};

/** One line on what the Tuner is doing now, beyond its phase; null when the phase says it all. */
export function nowLine(s: Pick<TunerStatus, "mode" | "phase" | "alts">): Line | null {
  const count = s.alts.filter((a) => a.level > 0 && (a.exempt === null || a.exempt === "refused")).length;
  const watch = s.mode === "watch";
  switch (s.phase) {
    case "protecting":
      return count ? line(watch ? "tuner.now.wouldHold" : "tuner.now.holding", { count }) : null;
    case "easing":
      return count ? line(watch ? "tuner.now.wouldEase" : "tuner.now.easing", { count }) : null;
    case "steady":
      return line("tuner.now.steady");
    case "learning":
      return line("tuner.now.learning");
    case "notAlts":
      return line("tuner.now.notAlts");
    case "noAlts":
      return line("tuner.now.noAlts");
    case "checking":
      return line("tuner.now.checking");
    case "ramping":
      return line("tuner.now.ramping");
    default:
      return null;
  }
}

/** Why a Quick check can't start now, in the order `tuner_check` refuses; null when it can. */
export function checkBlock(s: Pick<TunerStatus, "phase" | "cpuOnly">): Key | null {
  switch (s.phase) {
    case "learning":
    case "steady":
    case "protecting":
    case "easing":
    case "notAlts":
      return s.cpuOnly === null ? null : "tuner.block.frames";
    case "checking":
      return "tuner.block.running";
    case "ramping":
      return "tuner.block.measuring";
    case "off":
      return "tuner.block.off";
    case "noAlts":
      return "tuner.block.noAlts";
    case "mainHeld":
      return "tuner.block.mainHeld";
    default:
      return "tuner.block.mainGame";
  }
}

/** Why Find my limit can't start now, in the order `tuner_ramp_start` refuses; null when it can. */
export function rampBlock(s: Pick<TunerStatus, "phase" | "cpuOnly">): Key | null {
  switch (s.phase) {
    case "steady":
    case "protecting":
    case "easing":
    case "noAlts":
      return s.cpuOnly === null ? null : "tuner.block.rampFrames";
    case "learning":
    case "notAlts":
      return "tuner.block.learning";
    case "checking":
    case "ramping":
      return "tuner.block.measuring";
    case "off":
      return "tuner.block.off";
    case "mainHeld":
      return "tuner.block.mainHeld";
    default:
      return "tuner.block.mainGame";
  }
}

/** The launch knob each Find my limit alt asks for, given what the user set: which ones stay theirs and which may alternate. */
export function rampKnobs(fpsCap: number, gpu: Gpu, cards: number, bootstrapper: boolean): { cap: Line | null; card: Line | null; free: Key | null } {
  const lanes = cards >= 2 && gpu === "auto" && !bootstrapper;
  return {
    cap: fpsCap > 0 ? line("tuner.sheet.capKept", { cap: fpsCap }) : null,
    card: cards >= 2 && gpu !== "auto" ? line("tuner.sheet.cardKept") : null,
    free: fpsCap > 0 ? (lanes ? "tuner.sheet.alternateCards" : null) : lanes ? "tuner.sheet.alternateBoth" : "tuner.sheet.alternateCaps",
  };
}

/** Newest-first items grouped by local calendar day, each day keyed by its local midnight. */
export function byDay<T extends { atMs: number }>(list: readonly T[]): { day: number; items: T[] }[] {
  const days: { day: number; items: T[] }[] = [];
  for (const item of list) {
    const d = new Date(item.atMs);
    const day = new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const last = days[days.length - 1];
    if (last?.day === day) last.items.push(item);
    else days.push({ day, items: [item] });
  }
  return days;
}

export const ANNOUNCE_GAP_MS = 10_000;

/** How long a new announcement waits so the live region speaks at most once per `ANNOUNCE_GAP_MS`. */
export const announceWait = (lastAt: number | null, now: number) => (lastAt === null ? 0 : Math.max(0, lastAt + ANNOUNCE_GAP_MS - now));
