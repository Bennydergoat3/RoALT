import { useState } from "react";
import { api, type AccountPatch, type AccountSummary, type Group, type Settings } from "../../api";
import { qk, useGroups, usePlatformCaps, useRunAccounts, useSetSettings, useSettings, useUpdateAccount } from "../../data";
import { useQueryClient } from "@tanstack/react-query";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Segmented, Switch, TextField } from "../../ui/controls";
import { Dialog } from "../../ui/Dialog";
import { toastError } from "../../ui/Toast";
import { accountName, Avatar, useRemoveAccounts } from "../accounts/shared";
import { Line } from "./parts";
import { basicsOf, clearPatch, everyone, fpsPatch, graphicsPatch, rejoins, relaunchesOnly, type Basic } from "./rules";

const FPS = [15, 30, 60, 0];

function useBasics(settings: Settings, accounts: AccountSummary[], groups: Group[], id: number | null) {
  const qc = useQueryClient();
  const run = new Map((useRunAccounts() ?? []).map((a) => [a.id, a]));
  const { mutateAsync: set } = useSetSettings();
  const { mutateAsync: update } = useUpdateAccount();
  const [busy, setBusy] = useState(false);
  const own = accounts.find((a) => a.id === id);
  const of = (a: AccountSummary) => basicsOf(settings, a, run.get(a.id) ?? a);
  const now = own ? of(own) : { ...everyone(settings), rejoinLocked: false, graphicsLocked: false };
  const act = (f: () => Promise<unknown>) => {
    setBusy(true);
    void f().catch(() => {}).finally(() => setBusy(false));
  };
  const patch = (a: AccountSummary, p: AccountPatch) => update({ id: a.id, patch: p });
  const idleFor = (ids: number[], on: boolean) =>
    api.accountsSetAntiAfk(ids, on).then(
      () => qc.invalidateQueries({ queryKey: qk.accounts }),
      (e: unknown) => {
        toastError(e);
        throw e;
      },
    );
  const others = () => accounts.filter((a) => a.id !== id);

  const setRejoin = (on: boolean) =>
    act(async () => {
      if (!own) return set({ autoRejoin: on, autoRestartOnCrash: on });
      if (on && !rejoins(settings)) {
        for (const a of others()) if (!a.allowDisconnect) await patch(a, { allowDisconnect: true });
        await patch(own, { allowDisconnect: false });
        return set({ autoRejoin: true, autoRestartOnCrash: true });
      }
      return patch(own, { allowDisconnect: !on });
    });
  const setIdle = (on: boolean) =>
    act(async () => {
      const everyones = (enabled: boolean) => set({ antiAfk: { ...settings.antiAfk, enabled } });
      if (!own) return everyones(on);
      if (on && !settings.antiAfk.enabled) {
        await idleFor(others().map((a) => a.id), false);
        await idleFor([own.id], true);
        return everyones(true);
      }
      return idleFor([own.id], on);
    });

  const all = everyone(settings);
  const differs = (what: Basic) => (own || ((what === "rejoin" || what === "idle") && !all[what]) ? [] : accounts.filter((a) => of(a)[what] !== all[what]));
  const fixable = (what: Basic) => differs(what).filter((a) => !(what === "rejoin" ? of(a).rejoinLocked : what === "lowGraphics" && of(a).graphicsLocked));
  const groupFps = (a: AccountSummary) => groups.some((g) => a.groupIds.includes(g.id) && g.defaults.fpsCap);
  const useForAll = (what: Basic) =>
    act(async () => {
      const list = fixable(what);
      if (what === "idle") return idleFor(list.map((a) => a.id), true);
      for (const a of list)
        await patch(a, what === "rejoin" ? { allowDisconnect: false } : what === "fpsCap" && groupFps(a) ? fpsPatch(a, all.fpsCap) : clearPatch(a, what));
    });

  return {
    own, now, busy, differs, fixable, useForAll, setRejoin, setIdle,
    setLow: (lowGraphics: boolean) => act(() => (own ? patch(own, graphicsPatch(own, lowGraphics)) : set({ lowGraphics }))),
    setFps: (fps: number) => act(() => (own ? patch(own, fpsPatch(own, fps)) : set({ fpsCap: fps }))),
    setMute: (muteOnLaunch: boolean) => act(() => (own ? patch(own, { profile: { ...own.profile, muteOnLaunch } }) : set({ muteOnLaunch }))),
    setLayout: (on: boolean) => act(() => set({ windowLayout: on ? "fit" : "off" })),
  };
}

export function Basics({ accounts, only = null, onPick }: { accounts: AccountSummary[]; only?: number | null; onPick: (id: number | null) => void }) {
  const settings = useSettings().data;
  return settings ? <Rows settings={settings} accounts={accounts} only={only} onPick={onPick} /> : null;
}

function Rows({ settings, accounts, only, onPick }: { settings: Settings; accounts: AccountSummary[]; only: number | null; onPick: (id: number | null) => void }) {
  const caps = usePlatformCaps();
  const groups = useGroups().data ?? [];
  const b = useBasics(settings, accounts, groups, only);
  const { own, now } = b;
  const except = (what: Basic) => {
    const n = b.differs(what).length;
    return n > 0 && (
      <span className="simple-except">
        {t("simple.except", { count: n })}
        {b.fixable(what).length > 0 && <button type="button" className="simple-link" disabled={b.busy} onClick={() => b.useForAll(what)}>{t("simple.useForAll")}</button>}
      </span>
    );
  };
  const lockedBy = (what: "allowDisconnect" | "fullQuality") =>
    t("simple.groupLocked", { name: groups.find((g) => own?.groupIds.includes(g.id) && g.defaults[what])?.name ?? "" });
  const unsure = !!own && relaunchesOnly(settings);
  const rejoinHint = now.rejoinLocked ? lockedBy("allowDisconnect") : unsure ? t("simple.rejoinFirst") : t("simple.rejoinText");
  return (
    <div className="flex flex-col gap-3.5">
      {accounts.length > 1 && (
        <div className="simple-people" role="group" aria-label={t("simple.settingsWho")}>
          <button type="button" className="chip" aria-pressed={!own} onClick={() => onPick(null)}>{t("common.allAccounts")}</button>
          {accounts.map((a) => (
            <button key={a.id} type="button" className="chip" aria-pressed={own?.id === a.id} onClick={() => onPick(a.id)}>
              <Avatar account={a} size={18} />
              <span className="truncate max-w-[160px]">{accountName(a)}</span>
            </button>
          ))}
        </div>
      )}
      <div className="panel simple-lines">
        <Line label={t("simple.graphics")} hint={<>{now.graphicsLocked ? lockedBy("fullQuality") : t("simple.graphicsText")}{except("lowGraphics")}</>}>
          <Segmented label={t("simple.graphics")} value={now.lowGraphics ? "low" : "normal"} options={[{ value: "low", label: t("simple.low"), disabled: now.graphicsLocked }, { value: "normal", label: t("simple.normal") }]} onChange={(v) => b.setLow(v === "low")} />
        </Line>
        <Line label={t("simple.fps")} hint={<>{FPS.includes(now.fpsCap) ? t("simple.fpsText") : t("simple.custom", { value: now.fpsCap })}{except("fpsCap")}</>}>
          <Segmented label={t("simple.fps")} value={now.fpsCap} options={FPS.map((value) => ({ value, label: value || t("simple.noLimit") }))} onChange={b.setFps} />
        </Line>
        {caps.perClientMute && (
          <Line label={t("simple.mute")} hint={except("mute")}>
            <Switch label={t("simple.mute")} checked={now.mute} disabled={b.busy} onChange={b.setMute} />
          </Line>
        )}
        <Line label={t("simple.rejoin")} hint={<>{rejoinHint}{except("rejoin")}</>}>
          <Switch label={t("simple.rejoin")} checked={now.rejoin} disabled={b.busy || now.rejoinLocked || unsure} onChange={b.setRejoin} />
        </Line>
        {caps.antiAfk && (
          <Line label={t("simple.idle")} hint={<>{t("simple.idleText")}{except("idle")}</>}>
            <Switch label={t("simple.idle")} checked={now.idle} disabled={b.busy} onChange={b.setIdle} />
          </Line>
        )}
        {!own && caps.windowControl && (
          <Line label={t("simple.layout")} hint={t("simple.layoutText")}>
            <Switch label={t("simple.layout")} checked={settings.windowLayout !== "off"} disabled={b.busy} onChange={b.setLayout} />
          </Line>
        )}
      </div>
    </div>
  );
}

export function BasicsDialog({ accounts, only, open, onClose }: { accounts: AccountSummary[]; only: number | null; open: boolean; onClose: () => void }) {
  const [who, setWho] = useState(only);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setWho(only);
  }
  const update = useUpdateAccount({ quiet: true });
  const removing = useRemoveAccounts(accounts, onClose);
  const own = accounts.find((a) => a.id === who);
  return (
    <>
      <Dialog open={open} onClose={onClose} title={own ? t("simple.settingsFor", { name: accountName(own) }) : t("app.nav.settings")} width={660}>
        <div className="dlg-body scroll simple-dialog">
          <Basics accounts={accounts} only={own?.id ?? null} onPick={setWho} />
          {own && (
            <div className="panel simple-lines">
              <Line label={t("servers.name")}>
                <TextField key={own.id} label={t("servers.name")} value={own.alias} placeholder={own.displayName} onCommit={(alias) => update.mutateAsync({ id: own.id, patch: { alias } }).catch((e: unknown) => { toastError(e); throw e; })} />
              </Line>
            </div>
          )}
        </div>
        <div className="dlg-foot">
          {own && <Button variant="danger" className="me-auto" icon="trash" onClick={() => removing.ask([own.id])}>{t("common.removeEllipsis")}</Button>}
          <Button variant="primary" onClick={onClose}>{t("common.done")}</Button>
        </div>
      </Dialog>
      {removing.dialogs}
    </>
  );
}
