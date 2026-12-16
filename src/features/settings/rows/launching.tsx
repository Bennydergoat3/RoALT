import { useEffect, useId, useState, type ReactNode } from "react";
import { useQuery, useQueryClient, type UseQueryResult } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { usePlatformOs } from "../../../app/platform";
import { api, asError, events, type InstallProgress, type RobloxClient } from "../../../api";
import { qk, useMultiStatus, useRobloxClient } from "../../../data";
import { fmtClock, t, type Key } from "../../../i18n";
import { Skeleton } from "../../../ui/Bits";
import { Button } from "../../../ui/Button";
import { NumberField, Switch } from "../../../ui/controls";
import { Checkbox, Field } from "../../../ui/Field";
import { Meter } from "../../../ui/Meter";
import { Morph, Swap } from "../../../ui/motion";
import { Popover, useAnchor } from "../../../ui/Popover";
import { StatusPill, TONE_COLOR, TONE_SHAPE, type Tone } from "../../../ui/Status";
import { friendly, toast } from "../../../ui/Toast";
import { MultiNotice, useMultiToggle } from "../../launch/MultiNotice";
import { useNow } from "../../launch/Running";
import { useRow } from "../kit/rowError";
import { SettingRow } from "../kit/SettingRow";

function MultiSwitch() {
  const { ctx, describedBy, setError } = useRow();
  const multi = useMultiStatus().data;
  const { toggle, dialog } = useMultiToggle(() => setError(null), (e) => setError(friendly(asError(e))));
  return (
    <>
      <Switch label={t("settings.multi")} checked={multi?.enabled ?? ctx.s.multiInstance} onChange={toggle} describedBy={describedBy} />
      {dialog}
    </>
  );
}

function BreakerFields() {
  const { entry, ctx, write, setError, describedBy } = useRow();
  return (
    <span className="flex flex-wrap items-center gap-3">
      <NumberField
        name={`${t(entry.label)}, ${t("settings.unit.relaunches")}`}
        unit={t("settings.unit.relaunches")}
        short={t("settings.unit.tries")}
        min={1}
        max={20}
        value={ctx.s.breakerMax}
        onCommit={(breakerMax) => void write({ breakerMax })}
        onInvalid={setError}
        describedBy={describedBy}
      />
      <NumberField
        label={t("settings.breakerIn")}
        unit={t("settings.unit.minutes")}
        short={t("settings.unit.min")}
        min={1}
        max={240}
        value={ctx.s.breakerWindowMin}
        onCommit={(breakerWindowMin) => void write({ breakerWindowMin })}
        onInvalid={setError}
        describedBy={describedBy}
      />
    </span>
  );
}

const SHUTDOWN_PRESETS = [30, 60, 120, 240, 480];

function duration(secs: number) {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = Math.floor(secs % 60);
  const pad = (n: number) => String(n).padStart(2, "0");
  return h ? t("settings.durHours", { h, m: pad(m) }) : m ? t("settings.durMinutes", { m, s: pad(s) }) : t("settings.durSeconds", { s });
}

function nextAt(hhmm: string) {
  const [h, m] = hhmm.split(":").map(Number);
  const at = new Date();
  at.setHours(h, m, 0, 0);
  if (at.getTime() <= Date.now()) at.setDate(at.getDate() + 1);
  return at.getTime();
}

function Countdown({ at, label }: { at: number; label: Key }) {
  const now = useNow(1000);
  return (
    <span className="mono text-[13px]" role="timer">
      {t(label, { left: duration(Math.max(0, (at - now) / 1000)), time: fmtClock(at) })}
    </span>
  );
}

type When = { atMs?: number; inSecs?: number };
type TimerLabels = { title: Key; atLabel: Key; set: Key; off: Key; left: Key };

function TimerControls({ status, queryKey, schedule, cancel, labels, children }: {
  status: UseQueryResult<number | null>;
  queryKey: readonly string[];
  schedule: (when: When) => Promise<number | null>;
  cancel: () => Promise<number | null>;
  labels: TimerLabels;
  children?: ReactNode;
}) {
  const row = useRow();
  const qc = useQueryClient();
  const [time, setTime] = useState("");
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState(false);
  const anchor = useAnchor();
  const pop = useId();
  const run = (p: Promise<number | null>, done: (at: number | null) => string) => {
    setBusy(true);
    row.setError(null);
    p.then(
      (at) => {
        qc.setQueryData(queryKey, at);
        toast(done(at));
      },
      row.fail,
    ).finally(() => {
      document.getElementById(pop)?.hidePopover();
      setBusy(false);
      row.refocus(qc.getQueryData(queryKey) == null ? "[popovertarget]" : "[data-cancel]");
    });
  };
  const set = (when: When) => run(schedule(when), (at) => t(labels.set, { time: fmtClock(at ?? 0) }));

  if (status.isError) return <Button size="md" onClick={() => void status.refetch()}>{t("common.tryAgain")}</Button>;
  if (status.data === undefined) return <Skeleton width={104} height={34} radius={999} />;
  const at = status.data;
  return (
    <Morph innerClassName="gap-3">
      <Swap k={at === null ? "idle" : "set"}>
        {at === null ? (
          <>
            <Button size="md" popoverTarget={pop} style={anchor.style} aria-haspopup="dialog" aria-expanded={open} disabled={busy}>
              {t("settings.shutdownSchedule")}
            </Button>
            <Popover id={pop} anchor={anchor.name} placement="below-end" role="dialog" label={t(labels.title)} onToggle={(on) => {
                setOpen(on);
                if (on) requestAnimationFrame(() => document.getElementById(pop)?.querySelector<HTMLElement>("button:not(:disabled)")?.focus());
              }} className="w-[296px]">
              <div className="flex flex-col gap-4 p-2.5">
                <div className="flex flex-wrap gap-1.5">
                  {SHUTDOWN_PRESETS.map((m) => (
                    <Button key={m} size="sm" className="mono" disabled={busy} onClick={() => set({ inSecs: m * 60 })}>
                      {m < 60 ? t("settings.minutesShort", { n: m }) : t("settings.hoursShort", { n: m / 60 })}
                    </Button>
                  ))}
                </div>
                <Field label={t(labels.atLabel)}>
                  {({ id }) => (
                    <span className="flex items-center gap-2">
                      <input id={id} className="field mono flex-1 min-w-0" type="time" value={time} onChange={(e) => setTime(e.target.value)} />
                      <Button size="sm" disabled={busy || !time} onClick={() => set({ atMs: nextAt(time) })}>
                        {t("settings.atThisTime")}
                      </Button>
                    </span>
                  )}
                </Field>
                {children}
              </div>
            </Popover>
          </>
        ) : (
          <>
            <Countdown at={at} label={labels.left} />
            <Button size="md" busy={busy} disabled={busy} data-cancel onClick={() => run(cancel(), () => t(labels.off))}>
              {t("common.cancel")}
            </Button>
          </>
        )}
      </Swap>
    </Morph>
  );
}

const SHUTDOWN_LABELS: TimerLabels = { title: "settings.shutdown", atLabel: "settings.shutdownAtLabel", set: "settings.shutdownAt", off: "settings.shutdownOff", left: "settings.shutdownIn" };
const CLOSE_AT_LABELS: TimerLabels = { title: "settings.closeAt", atLabel: "settings.closeAtLabel", set: "settings.closeAtSet", off: "settings.closeAtOff", left: "settings.closeAtIn" };

export function ShutdownRow() {
  const os = usePlatformOs();
  const [closeClients, setCloseClients] = useState(true);
  const status = useQuery({ queryKey: qk.shutdown, queryFn: api.shutdownStatus, staleTime: 0 });
  return (
    <SettingRow
      id="shutdown"
      detail={status.isError && <span className="alert">{friendly(asError(status.error))}</span>}
      more={<p>{t(os !== "windows" ? "settings.shutdownHintOwn" : closeClients ? "settings.shutdownHintClose" : "settings.shutdownHint")}</p>}
    >
      <TimerControls status={status} queryKey={qk.shutdown} schedule={(w) => api.shutdownSchedule(w, closeClients)} cancel={api.shutdownCancel} labels={SHUTDOWN_LABELS}>
        <Checkbox checked={closeClients} onChange={setCloseClients} label={t("settings.closeClientsFirst")} />
      </TimerControls>
    </SettingRow>
  );
}

export function CloseAtRow() {
  const status = useQuery({ queryKey: qk.closeAt, queryFn: api.closeAtStatus, staleTime: 0 });
  return (
    <SettingRow id="closeAt" detail={status.isError && <span className="alert">{friendly(asError(status.error))}</span>} more={<p>{t("settings.closeAtHint")}</p>}>
      <TimerControls status={status} queryKey={qk.closeAt} schedule={api.closeAtSchedule} cancel={api.closeAtCancel} labels={CLOSE_AT_LABELS} />
    </SettingRow>
  );
}

const ROBLOX_DOWNLOAD = "https://www.roblox.com/download";

function pill(c: RobloxClient): [Tone, string] {
  if (!c.path) return ["attention", t("settings.clientNotInstalled")];
  if (c.bootstrapper) return ["info", t("settings.clientBootstrapper")];
  return c.outdated ? ["attention", t("settings.clientOutdatedBadge")] : ["ok", t("settings.clientDetected")];
}

function version(c: RobloxClient) {
  if (!c.path || c.bootstrapper) return null;
  if (c.outdated && c.latest) return t("settings.clientOutdated", { version: c.version ?? t("settings.versionUnknown"), latest: c.latest });
  return c.latest && c.version === c.latest ? t("settings.clientLatest", { version: c.version }) : (c.version ?? t("settings.versionUnknown"));
}

function installStep(p: InstallProgress | null) {
  switch (p?.stage) {
    case "downloading":
      return t("settings.installDownloading", { percent: p.percent });
    case "verifying":
      return t("settings.installVerifying");
    case "installing":
      return t("settings.installRunning");
    default:
      return null;
  }
}

function Install({ client }: { client: RobloxClient }) {
  const row = useRow();
  const qc = useQueryClient();
  const [progress, setProgress] = useState<InstallProgress | null>(null);
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const un = events.onRobloxInstall(setProgress);
    return () => void un.then((f) => f());
  }, []);
  const step = installStep(progress);

  async function install() {
    setBusy(true);
    setFailed(false);
    row.setError(null);
    row.setResult(null);
    try {
      const c = await api.robloxInstall();
      qc.setQueryData(qk.client, c);
      row.setResult(c.version ? t("settings.robloxInstalledVersion", { version: c.version }) : t("settings.robloxInstalled"));
    } catch (e) {
      setFailed(true);
      row.fail(e);
    } finally {
      setBusy(false);
      row.refocus();
    }
  }

  return (
    <Morph innerClassName="gap-2">
      <Swap k={step ? "busy" : "idle"}>
        {step ? (
          <span role="status" className="flex items-center gap-3 text-[13px] text-fg-2">
            {progress?.stage === "downloading" ? <Meter value={progress.percent} label={t("settings.installDownloadingStage")} className="w-28" /> : <span aria-hidden="true" className="live-bar w-28" />}
            <span aria-hidden="true">{step}</span>
            <span className="sr-only">{progress?.stage === "downloading" ? t("settings.installDownloadingStage") : step}</span>
          </span>
        ) : (
          <>
            {failed && (
              <Button size="md" variant="ghost" iconEnd="external" onClick={() => openUrl(ROBLOX_DOWNLOAD).catch(row.fail)}>
                roblox.com/download
              </Button>
            )}
            <Button size="md" variant={client.path ? "secondary" : "primary"} disabled={busy} aria-describedby={row.describedBy} onClick={() => void install()}>
              {!client.path ? t("settings.installRoblox") : client.outdated ? t("settings.updateRoblox") : t("settings.reinstallRoblox")}
            </Button>
          </>
        )}
      </Swap>
    </Morph>
  );
}

export function ClientCard() {
  const client = useQuery({ queryKey: qk.client, queryFn: api.robloxClient, staleTime: 0 });
  const c = client.data;
  const [tone, word] = c ? pill(c) : (["neutral", ""] as const);
  const v = c && version(c);
  return (
    <SettingRow
      id="client"
      title={
        c ? (
          <Swap k={word}>
            <StatusPill tone={tone} label={word} />
          </Swap>
        ) : client.isError ? undefined : (
          <Skeleton width={112} height={22} radius={999} />
        )
      }
      detail={
        client.isError ? (
          <span className="alert">{friendly(asError(client.error))}</span>
        ) : c?.path ? (
          <>
            {v && <span className="mono block truncate text-fg-2">{v}</span>}
            <span className="mono block truncate selectable" title={c.path}>{c.path}</span>
          </>
        ) : (
          c && t("settings.robloxMissing")
        )
      }
    >
      {client.isError ? <Button size="md" onClick={() => void client.refetch()}>{t("common.tryAgain")}</Button> : c && !c.bootstrapper && <Install client={c} />}
    </SettingRow>
  );
}

function BuildHealth() {
  const c = useRobloxClient().data;
  if (!c?.build) return null;
  const version = c.build;
  const [tone, text]: [Tone, string] =
    c.multi.state === "ok"
      ? ["ok", t("settings.multiBuildOk", { version, count: c.multi.clients })]
      : c.multi.state === "broken"
        ? ["attention", t("settings.multiBuildBroken", { version })]
        : ["neutral", t("settings.multiBuildUntested", { version })];
  return (
    <p className="mt-2 flex items-center gap-2 text-[13px] text-fg-2">
      <span aria-hidden="true" className="status-mark shrink-0" data-shape={TONE_SHAPE[tone]} style={{ color: TONE_COLOR[tone] }} />
      <span className="min-w-0 truncate" data-tip={text}>{text}</span>
    </p>
  );
}

export function MultiRow() {
  return (
    <SettingRow
      id="multi"
      below={
        <>
          <BuildHealth />
          <MultiNotice wanted={false} className="mt-3" />
        </>
      }
    >
      <MultiSwitch />
    </SettingRow>
  );
}

export function BreakerRow() {
  return (
    <SettingRow id="breaker">
      <BreakerFields />
    </SettingRow>
  );
}
