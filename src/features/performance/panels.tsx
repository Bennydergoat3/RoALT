import "./performance.css";
import { createContext, useContext, useRef, useState, type ReactNode } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { motion } from "motion/react";
import { api, type Profile } from "../../api";
import type { Limits } from "../../bindings/Limits";
import type { RoomSource } from "../../bindings/RoomSource";
import { qk, useAccounts, useGpuAdapters, useSetSettings, useSettings } from "../../data";
import { fmtNum, t, type Key } from "../../i18n";
import { Button, IconButton } from "../../ui/Button";
import { NumberField, Segmented, Switch } from "../../ui/controls";
import { Icon } from "../../ui/Icon";
import { Collapse, Morph, SPRING, Swap, TWEEN } from "../../ui/motion";
import { StatusPill } from "../../ui/Status";
import { toastError } from "../../ui/Toast";
import { fpsLabel, PREVIEW_FPS, usePreviewFps } from "../dashboard/previewFps";
import { useJumpTarget } from "../settings/jump";
import { useRow } from "../settings/kit/rowError";
import { SettingSection } from "../settings/kit/SettingSection";
import { SettingRow, type RowRenderers } from "../settings/kit/SettingRow";
import { BandwidthRow } from "./BandwidthRow";
import { FrameTimingRow } from "./FrameTimingRow";
import { benchApplied, ForThisPc } from "./ForThisPc";
import { FpsRow } from "./FpsControl";
import { Insights, INSIGHTS_KEY } from "./Insights";
import { FlagsDialog } from "./FlagsDialog";
import { FACTS_SHOWN, GPU_LABEL, isApplied, named, ownCaps, presetOf, PRESETS, recommend, type Preset } from "./presets";
import { ReviewDialog } from "./ReviewDialog";
import { ShareRow } from "./ShareRow";
import { TunerForgetRow, TunerPicksRow, WithTunerRow } from "./TunerRows";

function TinyFields() {
  const { ctx, write, setError, describedBy } = useRow();
  return (
    <span className="flex items-center gap-2">
      <NumberField unit={t("performance.tinyWidth")} short="×" min={16} max={7680} value={ctx.s.microWidth} onCommit={(microWidth) => void write({ microWidth })} onInvalid={setError} describedBy={describedBy} />
      <NumberField unit={t("performance.tinyHeight")} short="px" min={16} max={4320} value={ctx.s.microHeight} onCommit={(microHeight) => void write({ microHeight })} onInvalid={setError} describedBy={describedBy} />
    </span>
  );
}

function TinyBelow() {
  const { ctx } = useRow();
  return (
    <Collapse open={ctx.s.tinyOnLaunch}>
      <div className="pt-2.5">
        <TinyFields />
      </div>
    </Collapse>
  );
}

function BackgroundLimits() {
  const { ctx, write } = useRow();
  const a = ctx.s.adaptive;
  const put = (patch: Partial<Limits>) => void write({ adaptive: { ...a, background: { ...a.background, ...patch } } });
  return (
    <div className="perf-bg">
      {ctx.caps.cpuHardCap && (
        <div className="perf-bg-item">
          <span className="perf-bg-label">{t("launch.limits.cpu")}</span>
          <Segmented
            mono
            label={t("settings.adaptiveBgCpu")}
            value={a.background.cpuCap ?? 0}
            options={[0, 50, 25, 10, 5].map((c) => ({ value: c, label: c ? t("settings.percent", { n: c }) : t("common.off") }))}
            onChange={(c) => put({ cpuCap: c || null })}
          />
        </div>
      )}
      <label className="perf-bg-item">
        <span className="perf-bg-label">{t("launch.limits.eco")}</span>
        <Switch label={t("settings.adaptiveBgEco")} checked={a.background.eco} onChange={(eco) => put({ eco })} />
      </label>
      {ctx.caps.memoryTrim && (
        <div className="perf-bg-item">
          <span className="perf-bg-label">{t("launch.limits.trimEvery")}</span>
          <Segmented
            mono
            label={t("settings.adaptiveBgTrim")}
            value={a.background.trimEveryMin ?? -1}
            options={[-1, 0, 5, 15, 30, 60].map((m) => ({ value: m, label: m < 0 ? t("common.default") : m ? t("settings.minutesShort", { n: m }) : t("common.off") }))}
            onChange={(m) => put({ trimEveryMin: m < 0 ? null : m })}
          />
        </div>
      )}
    </div>
  );
}

function CustomFlagsRow() {
  return (
    <SettingRow id="customFlags">
      <CustomFlagsControl />
    </SettingRow>
  );
}

function CustomFlagsControl() {
  const { ctx, write, describedBy } = useRow();
  const setSettings = useSetSettings({ quiet: true });
  const [editing, setEditing] = useState(false);
  const global = ctx.s.customFlagsScope === "global";
  const count = Object.keys(ctx.s.customFlags).length;
  return (
    <span className="flex flex-wrap items-center justify-end gap-2">
      <Segmented
        label={t("flags.scope")}
        value={ctx.s.customFlagsScope}
        options={[{ value: "global" as const, label: t("flags.global") }, { value: "account" as const, label: t("flags.perAccount") }]}
        onChange={(customFlagsScope) => void write({ customFlagsScope })}
      />
      {global && (
        <Button size="md" icon="pencil" onClick={() => setEditing(true)} aria-describedby={describedBy}>
          {count ? t("flags.count", { count }) : t("flags.edit")}
        </Button>
      )}
      <FlagsDialog
        open={editing}
        onClose={() => setEditing(false)}
        title={t("flags.title")}
        flags={ctx.s.customFlags}
        onSave={(customFlags) => setSettings.mutateAsync({ customFlags })}
      />
    </span>
  );
}

function PreviewFpsRow() {
  const [fps, setFps] = usePreviewFps();
  return (
    <SettingRow id="previewFps">
      <Segmented mono label={t("dashboard.previewFps")} value={fps} options={PREVIEW_FPS.map((f) => ({ value: f, label: fpsLabel(f) }))} onChange={setFps} />
    </SettingRow>
  );
}

function GpuRow() {
  const adapters = useGpuAdapters().data ?? [];
  return <SettingRow id="gpu" detail={adapters.map((a) => `${t(GPU_LABEL[a.kind])}: ${a.name}`).join(" · ")} />;
}

export const PERFORMANCE_RENDERERS: RowRenderers = {
  gpu: GpuRow,
  fpsCap: FpsRow,
  tinyOnLaunch: () => <SettingRow id="tinyOnLaunch" below={<TinyBelow />} />,
  graySky: () => (
    <>
      <h3 className="perf-subhead">{t("performance.stripTitle")}</h3>
      <SettingRow id="graySky" />
    </>
  ),
  adaptiveBg: () => <SettingRow id="adaptiveBg" below={<BackgroundLimits />} />,
  previewFps: PreviewFpsRow,
  bandwidth: BandwidthRow,
  frameTiming: FrameTimingRow,
  customFlags: CustomFlagsRow,
  tunerForget: TunerForgetRow,
  tunerPicks: TunerPicksRow,
  fairCap: () => <WithTunerRow id="fairCap" />,
  loadShield: () => <WithTunerRow id="loadShield" />,
};

type Review = { open: (profile: Profile, facts?: string[], accounts?: number[]) => void; pick: (profile: Profile, facts: string[]) => void; picked: Profile | null };
const ROOM_SOURCE: Record<RoomSource, Key> = { tuner: "performance.specs.roomTuned", bench: "performance.specs.roomMeasured", guess: "performance.bench.room" };

const ReviewContext = createContext<Review | null>(null);
const useReview = () => useContext(ReviewContext)!;

export function ReviewProvider({ children }: { children: ReactNode }) {
  const settings = useSettings().data!;
  const qc = useQueryClient();
  const [review, setReview] = useState<{ profile: Profile; facts?: string[]; accounts?: number[] } | null>(null);
  const [picked, setPicked] = useState<Profile | null>(null);
  const closedAt = useRef(0);
  const open = (profile: Profile, facts?: string[], accounts?: number[]) => void (Date.now() - closedAt.current > 400 && setReview({ profile, facts, accounts }));
  const pick = (profile: Profile, facts: string[]) => {
    setPicked(profile);
    open(profile, facts);
  };
  return (
    <ReviewContext value={{ open, pick, picked }}>
      {children}
      <ReviewDialog
        profile={review?.profile ?? null}
        settings={settings}
        facts={review?.facts}
        accounts={review?.accounts}
        onApplied={review?.facts ? benchApplied : undefined}
        onClose={() => {
          closedAt.current = Date.now();
          setReview(null);
          void qc.invalidateQueries({ queryKey: INSIGHTS_KEY });
        }}
      />
    </ReviewContext>
  );
}

function PresetCard({ preset: p, active, fit, recommended, onPick }: { preset: Preset; active: boolean; fit?: string; recommended?: boolean; onPick: () => void }) {
  const ref = useRef<HTMLButtonElement>(null);
  useJumpTarget(p.id, ref);
  const facts = p.facts();
  const rest = facts.length - FACTS_SHOWN;
  return (
    <button ref={ref} type="button" className="btn preset" data-active={active || undefined} aria-haspopup="dialog" onClick={onPick}>
      <span className="perf-preset-head">
        <span className="section-title">
          {t(p.label)}
          {active && <span className="sr-only"> {t("performance.inUse")}</span>}
          {recommended && <> <span className="tag ms-1 align-middle">{t("performance.specs.recommended")}</span></>}
        </span>
        <span aria-hidden="true" className="tick tick-round">
          <motion.span className="grid" initial={false} animate={active ? { scale: 1, opacity: 1 } : { scale: 0.4, opacity: 0 }} transition={active ? SPRING.snappy : TWEEN.exit}>
            <Icon name="check" size={14} />
          </motion.span>
        </span>
      </span>
      <span className="text-fg-2">{t(p.tag)}</span>
      {fit && <span className="font-medium">{fit}</span>}
      <span className="perf-preset-facts">
        {facts.slice(0, FACTS_SHOWN).map((f) => (
          <span key={f}>{f}</span>
        ))}
        {rest > 0 && (
          <>
            <span aria-hidden="true" className="text-fg-3">+{fmtNum(rest)}</span>
            <span className="sr-only">{facts.slice(FACTS_SHOWN).join(". ")}</span>
          </>
        )}
      </span>
    </button>
  );
}

export function PresetsPanel({ block }: { block?: string }) {
  const settings = useSettings().data!;
  const { open, picked } = useReview();
  const presets = useRef<HTMLDivElement>(null);
  useJumpTarget("presets", presets);

  const candidates = [...PRESETS, ...(picked && named(picked) ? [{ label: "performance.bench.title" as Key, profile: picked }] : [])];
  const accounts = useAccounts().data ?? [];
  const active = ownCaps(accounts) ? undefined : candidates.find((p) => isApplied(p.profile, settings));
  const using = active ? t("performance.using", { name: t(active.label) }) : t("performance.custom");
  const specs = useQuery({ queryKey: ["specs"], queryFn: api.performanceSpecs, staleTime: 5 * 60_000 }).data;
  const want = Math.max(1, accounts.filter((a) => a.status === "valid").length);
  const pick = specs && recommend(specs.rooms, want, specs.integrated);
  const fitOf = (id: string) => {
    if (!specs || !(id in specs.rooms)) return undefined;
    const n = specs.rooms[id as keyof typeof specs.rooms];
    if (id === pick && n < want) return t("performance.specs.notAll", { n: fmtNum(n), m: fmtNum(want) });
    return t(ROOM_SOURCE[specs.source[id as keyof typeof specs.source]], { n: fmtNum(n) });
  };
  const gb = (mb: number) => fmtNum(mb / 1024, { maximumFractionDigits: 1 });

  return (
    <section className="set-section perf-top" data-block={block} aria-label={t("performance.presets")}>
      <div className="perf-title">
        <Morph className="relative">
          <Swap k={using}>
            <StatusPill tone="neutral" shape={active ? "dot" : "ring"} label={using} />
          </Swap>
        </Morph>
        <p className="page-sub">{t("performance.intro")}</p>
      </div>
      <div ref={presets} className="perf-presets">
        {PRESETS.map((p) => (
          <PresetCard key={p.id} preset={p} active={p === active} fit={fitOf(p.id)} recommended={p.id === pick} onPick={() => open(p.profile)} />
        ))}
      </div>
      {specs && (
        <p className="meta">
          {[t("performance.bench.pc", { cores: fmtNum(specs.threads), gb: gb(specs.ramMb) }), specs.cpu, specs.gpu && t("performance.specs.gpu", { gpu: specs.gpu, gb: gb(specs.vramMb) })].filter(Boolean).join(" · ")}
          <br />
          {t("performance.specs.hint")}
        </p>
      )}
    </section>
  );
}

export function BenchPanel({ block }: { block?: string }) {
  const settings = useSettings().data!;
  const [previewFps] = usePreviewFps();
  const { pick, open } = useReview();
  return (
    <section className="set-section" data-block={block}>
      <Insights onReview={open} />
      <ForThisPc settings={settings} previewFps={previewFps} onReview={pick} />
    </section>
  );
}

export function SharePanel({ block }: { block?: string }) {
  return <ShareRow block={block} onProfile={useReview().open} />;
}

export function GameRulesPanel({ block }: { block?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useJumpTarget("gameRules", ref);
  const qc = useQueryClient();
  const rules = useQuery({ queryKey: qk.gameRules, queryFn: api.gameRules }).data ?? [];
  const remove = (universeId: number) => api.gameRuleRemove(universeId).then(() => qc.invalidateQueries({ queryKey: qk.gameRules }), toastError);
  return (
    <SettingSection sub label="performance.gameRules" block={block}>
      <div ref={ref} className="set-row">
        <p className="set-text set-hint">{t("performance.gameRulesHint")}</p>
        {rules.length ? (
          <ul className="flex flex-col gap-1">
            {rules.map((r) => (
              <li key={r.universeId} className="set-line">
                <span className="set-text min-w-0 truncate">{r.name}</span>
                <span className="set-control">
                  <span className="text-fg-2">{t(presetOf(r.profile)?.label ?? "performance.custom")}</span>
                  <IconButton icon="trash" size="sm" label={t("performance.gameRuleRemove", { name: r.name })} onClick={() => void remove(r.universeId)} />
                </span>
              </li>
            ))}
          </ul>
        ) : (
          <p className="text-fg-2">{t("performance.gameRulesEmpty")}</p>
        )}
      </div>
    </SettingSection>
  );
}
