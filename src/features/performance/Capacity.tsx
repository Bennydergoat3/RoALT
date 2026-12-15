import { useId, useMemo, useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import type { BenchEstimate } from "../../bindings/BenchEstimate";
import type { BenchLimit } from "../../bindings/BenchLimit";
import type { BenchPhase } from "../../bindings/BenchPhase";
import type { BenchPreset } from "../../bindings/BenchPreset";
import type { BenchResult } from "../../bindings/BenchResult";
import { qk, useAccounts } from "../../data";
import { fmtNum, t, type Key } from "../../i18n";
import { announce } from "../../ui/a11y";
import { Button } from "../../ui/Button";
import { Segmented } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { StatusPill } from "../../ui/Status";
import { copyText, toast, toastError } from "../../ui/Toast";
import { AccountPicker } from "../launch/AccountPicker";
import { useJumpTarget } from "../settings/jump";
import { SettingSection } from "../settings/kit/SettingSection";

const HOST = "roalt-bench.roalt-counterlive.workers.dev";
const PRESETS: BenchPreset[] = ["P", "W", "A", "M"];
const PRESET_NAME: Record<BenchPreset, Key> = { P: "performance.capacity.preset.P", W: "performance.capacity.preset.W", A: "performance.capacity.preset.A", M: "performance.capacity.preset.M" };
const PRESET_HINT: Record<BenchPreset, Key> = { P: "performance.capacity.presetHint.P", W: "performance.capacity.presetHint.W", A: "performance.capacity.presetHint.A", M: "performance.capacity.presetHint.M" };
const PHASE: Record<BenchPhase, Key> = {
  idle: "performance.capacity.phase.launching",
  baseline: "performance.capacity.phase.baseline",
  launching: "performance.capacity.phase.launching",
  settling: "performance.capacity.phase.settling",
  measuring: "performance.capacity.phase.measuring",
  holding: "performance.capacity.phase.holding",
  uploading: "performance.capacity.phase.uploading",
  done: "performance.capacity.phase.uploading",
};
const LIMIT: Record<BenchLimit, Key> = {
  Frames: "performance.capacity.limit.Frames",
  Ram: "performance.capacity.limit.Ram",
  Cpu: "performance.capacity.limit.Cpu",
  Gpu: "performance.capacity.limit.Gpu",
  Join: "performance.capacity.limit.Join",
  Accounts: "performance.capacity.limit.Accounts",
};
const UNCERTAINTY: Record<string, Key> = { high: "performance.capacity.uncertainty.high", medium: "performance.capacity.uncertainty.medium", low: "performance.capacity.uncertainty.low" };

function estimateText(e: BenchEstimate): string {
  if (e.basis === "none" || e.nMedian === undefined) return t("performance.capacity.estimateNone");
  return t("performance.capacity.estimated", {
    low: fmtNum(e.nP25 ?? e.nMedian),
    n: fmtNum(e.nMedian),
    uncertainty: t(UNCERTAINTY[e.uncertainty ?? "high"] ?? UNCERTAINTY.high),
    samples: fmtNum(e.samples ?? 0),
  });
}

function Result({ r, onDelete, deleting }: { r: BenchResult; onDelete: () => void; deleting: boolean }) {
  const verified = r.verdict?.status === "verified";
  const status = r.uploaded ? (verified ? t("performance.capacity.verified") : t("performance.capacity.unverified")) : t("performance.capacity.local");
  return (
    <div className="flex flex-col gap-2">
      <StatusPill
        tone={verified ? "ok" : r.uploaded ? "warn" : "neutral"}
        label={t(r.more ? "performance.capacity.resultMore" : "performance.capacity.result", { n: fmtNum(r.n), preset: t(PRESET_NAME[r.preset]) })}
        detail={status}
      />
      <span className="set-hint">
        {[
          !r.more && t(LIMIT[r.limit]),
          r.stability !== null && t("performance.capacity.stability", { pct: fmtNum(r.stability / 10, { maximumFractionDigits: 1 }) }),
          r.battery && t("performance.capacity.battery"),
        ]
          .filter(Boolean)
          .join(" · ")}
      </span>
      {r.verdict && r.verdict.reasons.length > 0 && <span className="set-hint">{t("performance.capacity.reasons", { reasons: r.verdict.reasons.join(", ") })}</span>}
      {r.uploadError && <span className="set-hint">{t("performance.capacity.uploadFailed", { why: r.uploadError })}</span>}
      {r.steps.length > 0 && (
        <ol className="set-hint flex flex-wrap gap-x-3" aria-label={t("performance.capacity.steps")}>
          {r.steps.map((s) => (
            <li key={s.n}>{t(s.passed ? "performance.capacity.stepOk" : "performance.capacity.stepFail", { n: fmtNum(s.n), fps: fmtNum(s.fps, { maximumFractionDigits: 1 }) })}</li>
          ))}
        </ol>
      )}
      <span className="flex flex-wrap gap-2">
        {r.verdict && (
          <Button size="sm" icon="copy" onClick={() => void copyText(r.verdict!.settingsCode, t("performance.capacity.codeCopied"))}>
            {t("performance.capacity.copyCode")}
          </Button>
        )}
        {r.uploaded && (
          <Button size="sm" variant="ghost" busy={deleting} onClick={onDelete}>
            {t("performance.capacity.delete")}
          </Button>
        )}
      </span>
    </div>
  );
}

export function CapacityPanel({ block }: { block?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useJumpTarget("capacity", ref);
  const qc = useQueryClient();
  const status = useQuery({ queryKey: qk.bench, queryFn: api.benchStatus, staleTime: 0 }).data;
  const specs = useQuery({ queryKey: ["specs"], queryFn: api.performanceSpecs, staleTime: 5 * 60_000 }).data;
  const [preset, setPreset] = useState<BenchPreset>("P");
  const [estimate, setEstimate] = useState<{ preset: BenchPreset; e: BenchEstimate } | null>(null);
  const [busy, setBusy] = useState<"estimate" | "start" | "stop" | "delete" | null>(null);
  const [consent, setConsent] = useState(false);
  const [chosen, setChosen] = useState(false);
  const [picked, setPicked] = useState<number[]>([]);
  const accounts = useAccounts().data;
  const alts = useMemo(() => (accounts ?? []).filter((a) => !a.main && a.status !== "invalid"), [accounts]);
  const order = picked.filter((id) => alts.some((a) => a.id === id));
  const fewest = preset === "M" ? 1 : 2;
  const tooFew = chosen && order.length < fewest ? (fewest === 1 ? t("tuner.block.pick") : t("performance.capacity.pickTwo")) : null;
  const textId = useId();
  const running = status?.running === true;

  const ask = () => {
    setBusy("estimate");
    api
      .benchEstimate(preset)
      .then((e) => setEstimate({ preset, e }), toastError)
      .finally(() => setBusy(null));
  };
  const start = (upload: boolean) => {
    setConsent(false);
    setBusy("start");
    api
      .benchStart({ preset, upload, accounts: chosen ? order : undefined })
      .then(() => announce(t("performance.capacity.started")), toastError)
      .finally(() => {
        setBusy(null);
        void qc.invalidateQueries({ queryKey: qk.bench });
      });
  };
  const stop = () => {
    setBusy("stop");
    api.benchStop().catch(toastError).finally(() => setBusy(null));
  };
  const remove = () => {
    setBusy("delete");
    api
      .benchDelete()
      .then(() => toast(t("performance.capacity.deleted")), toastError)
      .finally(() => {
        setBusy(null);
        void qc.invalidateQueries({ queryKey: qk.bench });
      });
  };

  const upload = {
    preset,
    n: "…",
    limit: "…",
    steps: [{ n: 1, t0: "…", t1: "…", etw: { "0": "…" } }],
    hold: { passed: "…", firstFps: "…", endFps: "…" },
    ac: "…",
    baselineCpuPct: "…",
    hardware: { cpu: specs?.cpu ?? "…", threads: specs?.threads ?? "…", ramGb: specs ? Math.round(specs.ramMb / 102.4) / 10 : "…", gpu: specs?.gpu ?? "…", vramGb: specs ? Math.round(specs.vramMb / 102.4) / 10 : "…", integrated: specs?.integrated ?? "…", osBuild: "…" },
    roaltVersion: "…",
  };

  return (
    <SettingSection sub label="performance.capacity.title" block={block}>
      <div ref={ref} className="set-row flex flex-col gap-3">
        <p className="set-text set-hint">{t("performance.capacity.intro")}</p>
        <Segmented
          label={t("performance.capacity.presetLabel")}
          value={preset}
          onChange={(p) => setPreset(p)}
          options={PRESETS.map((p) => ({ value: p, label: t(PRESET_NAME[p]), title: t(PRESET_HINT[p]), disabled: running }))}
        />
        <span className="set-hint">{t(PRESET_HINT[preset])}</span>
        <Segmented
          label={t("performance.capacity.accounts")}
          value={chosen ? "chosen" : "all"}
          onChange={(v) => setChosen(v === "chosen")}
          options={[
            { value: "all", label: t("performance.scopeAll"), disabled: running },
            { value: "chosen", label: t("performance.scopeChosen"), disabled: running },
          ]}
        />
        {chosen && <AccountPicker variant="list" accounts={alts} picked={order} onPicked={setPicked} label={t("tuner.sheet.accounts")} />}
        <div className="set-line">
          <span className="set-text min-w-0">
            {estimate?.preset === preset ? estimateText(estimate.e) : <span className="set-hint">{t("performance.capacity.estimateHint", { host: HOST })}</span>}
          </span>
          <span className="set-control">
            <Button size="sm" variant="ghost" busy={busy === "estimate"} disabled={busy !== null} onClick={ask}>
              {t("performance.capacity.estimate")}
            </Button>
          </span>
        </div>
        {running ? (
          <div className="set-line">
            <StatusPill
              tone="info"
              pulse
              label={t(PHASE[status!.phase])}
              detail={t("performance.capacity.progress", { n: fmtNum(status!.clients), planned: fmtNum(status!.planned) })}
            />
            <span className="set-control">
              <Button size="sm" variant="danger" busy={busy === "stop"} onClick={stop}>
                {t("performance.capacity.stop")}
              </Button>
            </span>
          </div>
        ) : (
          <span className="flex flex-col gap-1">
            <span>
              <Button busy={busy === "start"} disabled={busy !== null || tooFew !== null} onClick={() => setConsent(true)}>
                {t("performance.capacity.run")}
              </Button>
            </span>
            {tooFew && <span className="set-hint">{tooFew}</span>}
          </span>
        )}
        {status?.error && !running && <StatusPill tone="err" label={status.error} />}
        {status?.last && !running && <Result r={status.last} onDelete={remove} deleting={busy === "delete"} />}
      </div>
      <Dialog open={consent} onClose={() => setConsent(false)} title={t("performance.capacity.consentTitle")} width={520} describedBy={textId}>
        <div className="flex flex-col gap-3">
          <p id={textId} className="set-text">{t("performance.capacity.consentText", { host: HOST })}</p>
          <pre className="text-xs overflow-auto max-h-60 rounded-md p-2 bg-surface-3 select-text" tabIndex={0} aria-label={t("performance.capacity.consentData")}>
            {JSON.stringify(upload, null, 2)}
          </pre>
          <p className="set-hint">{t("performance.capacity.consentLocal")}</p>
          <div className="flex flex-wrap justify-end gap-2">
            <Button variant="ghost" onClick={() => setConsent(false)}>{t("common.cancel")}</Button>
            <Button onClick={() => start(false)}>{t("performance.capacity.runLocal")}</Button>
            <Button variant="primary" onClick={() => start(true)}>{t("performance.capacity.runUpload")}</Button>
          </div>
        </div>
      </Dialog>
    </SettingSection>
  );
}
