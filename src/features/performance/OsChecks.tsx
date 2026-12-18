import { useRef, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../../api";
import type { OsCheck } from "../../bindings/OsCheck";
import type { OsCheckId } from "../../bindings/OsCheckId";
import { qk, usePlatformCaps } from "../../data";
import { fmtNum, t, type Key } from "../../i18n";
import { announce } from "../../ui/a11y";
import { Button } from "../../ui/Button";
import { StatusPill } from "../../ui/Status";
import { toastError } from "../../ui/Toast";
import { useJumpTarget } from "../settings/jump";
import { SettingSection } from "../settings/kit/SettingSection";

const TITLE: Record<OsCheckId, Key> = { commit: "performance.os.commit", powerPlan: "performance.os.power", backgroundRecording: "performance.os.recording", remoteGpu: "performance.os.remoteGpu" };
const WHY: Record<OsCheckId, Key> = { commit: "performance.os.commitWhy", powerPlan: "performance.os.powerWhy", backgroundRecording: "performance.os.recordingWhy", remoteGpu: "performance.os.remoteGpuWhy" };
const gb = (n?: number) => fmtNum(n ?? 0, { maximumFractionDigits: 1 });

export function OsChecksPanel({ block }: { block?: string }) {
  const ref = useRef<HTMLDivElement>(null);
  useJumpTarget("osChecks", ref);
  const qc = useQueryClient();
  const os = usePlatformCaps().os;
  const mac = os === "macos";
  const linux = os === "linux";
  const checks = useQuery({ queryKey: qk.osChecks, queryFn: api.osChecks, staleTime: 0, refetchOnWindowFocus: true }).data;
  const visible = mac || linux ? checks?.filter((c) => c.id !== "backgroundRecording") : checks;
  const [busy, setBusy] = useState<OsCheckId | null>(null);
  const titleOf = (id: OsCheckId): Key =>
    id === "powerPlan" ? (mac ? "performance.os.powerMac" : linux ? "performance.os.powerLinux" : TITLE[id]) : TITLE[id];
  const whyOf = (id: OsCheckId): Key =>
    id === "powerPlan" ? (mac ? "performance.os.powerWhyMac" : linux ? "performance.os.powerWhyLinux" : WHY[id]) : WHY[id];
  const run = (c: OsCheck, undo: boolean) => {
    setBusy(c.id);
    api
      .osFix(c.id, undo)
      .then((next) => {
        qc.setQueryData(qk.osChecks, next);
        if (c.id !== "commit" && !mac && !linux) announce(t("performance.os.changed", { name: t(titleOf(c.id)) }));
      }, toastError)
      .finally(() => setBusy(null));
  };
  return (
    <SettingSection sub label={mac ? "performance.os.titleMac" : linux ? "performance.os.titleLinux" : "performance.os.title"} block={block}>
      <div ref={ref} className="set-row">
        <p className="set-text set-hint">{t(mac ? "performance.os.introMac" : linux ? "performance.os.introLinux" : "performance.os.intro")}</p>
        {visible?.every((c) => c.ok && !c.undo) ? (
          <StatusPill tone="ok" label={t("performance.os.allGood")} />
        ) : (
          <ul className="flex flex-col gap-2">
            {visible?.map((c) => (
              <li key={c.id} className="set-line">
                <span className="set-text min-w-0">
                  <StatusPill tone={c.ok ? "ok" : "warn"} label={t(titleOf(c.id))} detail={c.ok ? t("accounts.checkup.ok") : undefined} />
                  {!c.ok && <span className="set-hint block">{t(whyOf(c.id), { limit: gb(c.params.limitGb), ram: gb(c.params.ramGb) })}</span>}
                  {!c.ok && !mac && !linux && c.id === "commit" && <span className="set-hint block">{t("performance.os.commitSteps")}</span>}
                </span>
                <span className="set-control">
                  {c.undo && (
                    <Button size="sm" variant="ghost" busy={busy === c.id} disabled={busy !== null} onClick={() => run(c, true)}>
                      {t("performance.os.undo")}
                    </Button>
                  )}
                  {!c.ok && !linux && (!mac || c.id === "powerPlan") && (
                    <Button size="sm" busy={busy === c.id} disabled={busy !== null} onClick={() => run(c, false)}>
                      {t(mac ? "performance.os.openBattery" : c.id === "commit" ? "performance.os.openVm" : "performance.os.fix")}
                    </Button>
                  )}
                </span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </SettingSection>
  );
}
