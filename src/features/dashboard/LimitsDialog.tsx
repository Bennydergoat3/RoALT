import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import "./dashboard.css";
import { api, type Instance, type Limits } from "../../api";
import { useInstances, usePlatformCaps, useSettings } from "../../data";
import { t } from "../../i18n";
import { Disclosure } from "../../ui/Bits";
import { NumberField, Segmented, Switch } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { toast, toastError } from "../../ui/Toast";
import { isRunning, uptime } from "../launch/Running";
import { mb } from "../monitor/format";

export const CAPS = [0, 50, 25, 10, 5];
export const TRIMS = [-1, 0, 5, 15, 30, 60];
// JS numbers hold 53 bits exactly.
const CORES = Math.min(53, navigator.hardwareConcurrency || 1);
// Not bit operators: those cut numbers to 32 bits.
const hasCore = (mask: number, c: number) => Math.floor(mask / 2 ** c) % 2 === 1;
const allCores = 2 ** CORES - 1;

export function LimitsDialog({ instanceId, name, alsoIds = [], onClose }: { instanceId: string | null; name: string; alsoIds?: string[]; onClose: () => void }) {
  const inst = useInstances().data?.find((i) => i.id === instanceId && isRunning(i));
  return (
    <Dialog open={!!instanceId && !!inst} onClose={onClose} title={t("launch.running.limitsFor", { name })} width={560}>
      {inst && <LimitsBody inst={inst} alsoIds={alsoIds} />}
    </Dialog>
  );
}

function LimitsBody({ inst, alsoIds }: { inst: Instance; alsoIds: string[] }) {
  const caps = usePlatformCaps();
  const all = useInstances().data ?? [];
  const runningCount = all.filter(isRunning).length;
  const set = (patch: Partial<Limits>) => api.instanceSetLimits(inst.id, { ...inst.limits, ...patch }).catch(toastError);
  const [applyingAll, setApplyingAll] = useState(false);
  const applyAll = () => {
    setApplyingAll(true);
    api
      .instancesApplyLimits(inst.limits)
      .then((count) => toast(t("launch.limits.appliedAll", { count })), toastError)
      .finally(() => setApplyingAll(false));
  };
  const applySelected = () =>
    void Promise.allSettled(alsoIds.map((id) => api.instanceSetLimits(id, inst.limits))).then((r) => {
      const failed = r.find((x) => x.status === "rejected");
      if (failed) toastError(failed.reason);
      else toast(t("launch.limits.appliedAll", { count: alsoIds.length + 1 }));
    });
  const afk = useSettings().data?.antiAfk;
  const [trimming, setTrimming] = useState(false);
  const s = useSettings().data;
  const [winW, setWinW] = useState(s?.microWidth ?? 320);
  const [winH, setWinH] = useState(s?.microHeight ?? 240);
  const resize = (on: boolean) =>
    api.instanceMicro(inst.id, on, [winW, winH]).then(([w, h]) => {
      if (on && (w > winW || h > winH)) toast(t("dashboard.microKept", { w, h }));
    }, toastError);
  const classes = useQuery({ queryKey: ["topology"], queryFn: api.cpuTopology, enabled: caps.coreAffinity, staleTime: Infinity }).data ?? [];
  const eClass = Math.min(...classes);
  const mask = inst.limits.affinity ?? allCores;
  const toggleCore = (c: number) => {
    const next = hasCore(mask, c) ? mask - 2 ** c : mask + 2 ** c;
    if (next === 0) return toastError({ kind: "invalid", message: t("launch.limits.oneCore") });
    void set({ affinity: next === allCores ? null : next });
  };
  const trimNow = () => {
    setTrimming(true);
    api
      .instanceTrim(inst.id)
      .then(([before, after]) => toast(t("dashboard.trimmedFrom", { before: mb(before), after: mb(after) })), toastError)
      .finally(() => setTrimming(false));
  };
  return (
    <div className="flex flex-col gap-4 px-[22px] pb-5">
      {inst.throttled && inst.appliedLimits.cpuCap !== null && <p role="status" className="alert">{t("launch.running.throttled")}</p>}
      {caps.cpuHardCap && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span>{t("launch.limits.cpu")}</span>
          <Segmented
            mono
            label={t("launch.limits.cpu")}
            value={inst.limits.cpuCap ?? 0}
            options={CAPS.map((c) => ({ value: c, label: c ? t("settings.percent", { n: c }) : t("common.off") }))}
            onChange={(c) => set({ cpuCap: c || null })}
          />
        </div>
      )}
      <div className="flex items-center justify-between gap-2">
        <span>{t("launch.limits.eco")}</span>
        <Switch label={t("launch.limits.eco")} checked={inst.limits.eco} onChange={(eco) => set({ eco })} />
      </div>
      {caps.memoryTrim && (
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span>{t("launch.limits.trim")}</span>
          <span className="flex flex-wrap items-center gap-2">
            <Segmented
              mono
              label={t("launch.limits.trimEvery")}
              value={inst.limits.trimEveryMin ?? -1}
              options={TRIMS.map((m) => ({ value: m, label: m < 0 ? t("common.default") : m ? t("settings.minutesShort", { n: m }) : t("common.off") }))}
              onChange={(m) => set({ trimEveryMin: m < 0 ? null : m })}
            />
            <button className="btn btn-sm" disabled={trimming} onClick={trimNow}>
              {trimming ? t("launch.limits.trimming") : t("launch.limits.trimNow")}
            </button>
          </span>
        </div>
      )}
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span>{t("launch.limits.windowSize")}</span>
        <span className="flex flex-wrap items-center gap-2">
          <NumberField unit={t("performance.tinyWidth")} short="×" min={16} max={7680} value={winW} onCommit={setWinW} />
          <NumberField unit={t("performance.tinyHeight")} short="px" min={16} max={4320} value={winH} onCommit={setWinH} />
          <button className="btn btn-sm" onClick={() => void resize(true)}>{t("performance.apply")}</button>
          {inst.micro && <button className="btn btn-sm" onClick={() => void resize(false)}>{t("dashboard.normalSize")}</button>}
        </span>
      </div>
      {caps.coreAffinity && (
        <fieldset className="flex flex-col gap-1.5">
          <legend className="flex w-full items-center justify-between gap-2">
            {t("launch.limits.cores")}
            {inst.limits.affinity !== null && (
              <button type="button" className="btn btn-sm" onClick={() => set({ affinity: null })}>{t("launch.limits.allCores")}</button>
            )}
          </legend>
          {classes.length > 0 && <p className="text-xs text-fg-3">{t("launch.limits.hybridHint")}</p>}
          <div className="flex flex-wrap gap-2 mt-1.5">
            {Array.from({ length: CORES }, (_, c) => (
              <label key={c} className="flex items-center gap-1.5 w-14 text-xs text-fg-2 tabular-nums">
                <input type="checkbox" className="cb" checked={hasCore(mask, c)} onChange={() => toggleCore(c)} />
                {c}
                {c < classes.length && (
                  <>
                    <span aria-hidden="true">{classes[c] === eClass ? "E" : "P"}</span>
                    <span className="sr-only">{t(classes[c] === eClass ? "launch.limits.eCore" : "launch.limits.pCore")}</span>
                  </>
                )}
              </label>
            ))}
          </div>
        </fieldset>
      )}
      <div className="flex items-center justify-between gap-2">
        <span className="flex flex-col">
          <span>{t("launch.limits.antiAfk")}</span>
          <span className="text-xs text-fg-3">
            {!afk?.enabled ? t("launch.limits.afkOff") : inst.afkAt !== null ? t("launch.limits.lastKey", { ago: uptime(inst.afkAt, Date.now()) }) : t("launch.limits.noKey")}
          </span>
        </span>
        <Switch label={t("launch.limits.antiAfkClient")} checked={inst.antiAfk} onChange={(on) => api.instanceSetAntiAfk(inst.id, on).catch(toastError)} />
      </div>
      <p className="text-xs text-fg-3">{t("launch.limits.kept")}</p>
      {runningCount > 1 && (
        <div className="flex items-center justify-between gap-2 pt-1">
          <span className="text-xs text-fg-2">{t("launch.limits.applyAllHint")}</span>
          <span className="flex flex-wrap justify-end gap-2">
            {alsoIds.length > 0 && (
              <button type="button" className="btn btn-sm" onClick={applySelected}>
                {t("launch.limits.applySelected", { count: alsoIds.length + 1 })}
              </button>
            )}
            <button type="button" className="btn btn-sm" disabled={applyingAll} onClick={applyAll}>
              {t("launch.limits.applyAll", { count: runningCount })}
            </button>
          </span>
        </div>
      )}
      <Disclosure summary={t("settings.moreAbout", { label: t("monitor.limits") })} className="home-limits-help">
        {t("launch.limits.help")}
      </Disclosure>
    </div>
  );
}
