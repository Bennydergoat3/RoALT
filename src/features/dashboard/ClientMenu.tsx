import { useEffect, useRef } from "react";
import { api, type AccountSummary, type Instance, type Limits, type WindowShow } from "../../api";
import { useInstances, usePlatformCaps, useSettings, useUpdateAccount } from "../../data";
import { t } from "../../i18n";
import { ContextMenu, MenuCheckItem, MenuItem, MenuLabel, MenuSeparator } from "../../ui/Popover";
import { toast, toastError } from "../../ui/Toast";
import { launchOne, useLaunchStep } from "../launch/launchQueue";
import { copyRoaltLink } from "../launch/target";
import { mb } from "../monitor/format";

const CAPS = [0, 50, 25, 10, 5];

export type MenuAt = { inst: Instance; hidden: boolean; x: number; y: number; from: HTMLElement; beside?: number };

// Roblox's bootstrapper can leave a closing client under a new pid.
export const closeKey = (i: Instance) => `${i.id}:${i.pid}`;

export function ClientMenu({ at, account, onClose, afkOn, closing, onLimits, onCloseClient }: {
  at: MenuAt | null;
  account: AccountSummary | undefined;
  onClose: () => void;
  afkOn: boolean;
  closing: ReadonlySet<string>;
  onLimits: (id: string) => void;
  onCloseClient: (i: Instance, force: boolean) => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const caps = usePlatformCaps();
  const settings = useSettings().data;
  const step = useLaunchStep();
  const update = useUpdateAccount();
  const i = useInstances().data?.find((x) => x.id === at?.inst.id && x.state !== "exited");

  const gone = !!at && !i;
  useEffect(() => {
    if (gone && ref.current?.matches(":popover-open")) ref.current.hidePopover();
  }, [gone]);

  const server = i?.placeId && i.jobId ? ({ kind: "server", placeId: i.placeId, jobId: i.jobId } as const) : null;
  const tiny = { w: settings?.microWidth ?? 320, h: settings?.microHeight ?? 240 };
  const show = (what: WindowShow) => i && api.instanceShow(i.id, what).catch(toastError);
  const limits = (patch: Partial<Limits>) => i && api.instanceSetLimits(i.id, { ...i.limits, ...patch }).catch(toastError);
  const micro = () =>
    i &&
    api.instanceMicro(i.id, !i.micro).then(([w, h]) => {
      if (!i.micro && (w > tiny.w || h > tiny.h)) toast(t("dashboard.microKept", { w, h }));
    }, toastError);
  const trim = () => i && api.instanceTrim(i.id).then(([before, after]) => toast(t("dashboard.trimmedFrom", { before: mb(before), after: mb(after) })), toastError);

  return (
    <ContextMenu ref={ref} at={at} label={t("dashboard.clientActions")} className="home-menu" style={{ maxHeight: "calc(100vh - 8px)" }} onClose={onClose}>
      {i && at && (
        <>
          <MenuLabel>{t("launch.running.pid", { pid: i.pid })}</MenuLabel>
          {i.state === "disconnected" && !i.relaunching && account && (
            <MenuItem icon="play" disabled={step !== null} onSelect={() => void launchOne(account, i.target, i.fpsCap)}>{step ?? t("home.playAgain")}</MenuItem>
          )}
          <MenuItem icon="eye" onSelect={() => void show("focus")}>{t("home.show")}</MenuItem>
          {at.hidden ? (
            <MenuItem icon="external" onSelect={() => void show("restore")}>{t("dashboard.restore")}</MenuItem>
          ) : (
            <MenuItem icon="minimize" onSelect={() => void show("minimize")}>{t("dashboard.minimize")}</MenuItem>
          )}
          <MenuCheckItem checked={i.held} onChange={(on) => api.instanceTakeControl(i.id, on).catch(toastError)}>{t("dashboard.takeControl")}</MenuCheckItem>
          <MenuItem icon="grid" onSelect={() => void micro()}>{i.micro ? t("dashboard.normalSize") : t("dashboard.microWindow", tiny)}</MenuItem>
          {server && <MenuItem icon="link" onSelect={() => copyRoaltLink(server)}>{t("share.copyLink")}</MenuItem>}
          {account && !account.main && <MenuItem icon="star" onSelect={() => update.mutate({ id: account.id, patch: { main: true } })}>{t("home.makeMain")}</MenuItem>}
          <MenuSeparator />
          {caps.memoryTrim && <MenuItem icon="refresh" onSelect={() => void trim()}>{t("dashboard.trimMemory")}</MenuItem>}
          {caps.cpuHardCap && (
            <div role="group" aria-label={t("dashboard.cpuLimit")} className="home-menu-caps">
              <span className="flex-1 min-w-0 truncate">{t("dashboard.cpuLimit")}</span>
              {CAPS.map((c) => (
                <button
                  key={c}
                  type="button"
                  role="menuitemradio"
                  aria-checked={(i.limits.cpuCap ?? 0) === c}
                  aria-label={c ? t("dashboard.cpuLimitPct", { pct: c }) : t("dashboard.noCpuLimit")}
                  className="seg"
                  onClick={() => (i.limits.cpuCap ?? 0) !== c && void limits({ cpuCap: c || null })}
                >
                  {c || t("common.off")}
                </button>
              ))}
            </div>
          )}
          <MenuCheckItem checked={i.limits.eco} onChange={(eco) => void limits({ eco })}>{t("dashboard.efficiencyMode")}</MenuCheckItem>
          <MenuCheckItem checked={i.antiAfk && !i.held} disabled={i.held} onChange={(on) => api.instanceSetAntiAfk(i.id, on).catch(toastError)}>
            {afkOn ? t("dashboard.antiAfk") : t("dashboard.antiAfkOff")}
          </MenuCheckItem>
          <MenuItem icon="sliders" onSelect={() => onLimits(i.id)}>{t("home.limits")}</MenuItem>
          <MenuSeparator />
          <MenuItem icon="x" disabled={closing.has(closeKey(i))} onSelect={() => onCloseClient(i, false)}>{t("common.close")}</MenuItem>
          <MenuItem icon="x" danger onSelect={() => onCloseClient(i, true)}>{t("dashboard.forceClose")}</MenuItem>
        </>
      )}
    </ContextMenu>
  );
}
