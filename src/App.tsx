import { lazy, Suspense, useEffect, useId, useRef, useState } from "react";
import { QueryClientProvider, useQueryClient } from "@tanstack/react-query";
import { api, events, type VaultStatus } from "./api";
import { qk, queryClient, usePlatformCaps, useQaStatus, useSetSettings, useSettings, useVault } from "./data";
import { AppMenu } from "./app/AppMenu";
import { TitleTools } from "./app/TitleTools";
import { useTheme } from "./app/theme";
import { PublicNetworkBanner } from "./features/settings/PublicNetworkBanner";
import { QA_BUILD } from "./features/qa/build";
import { resetLaunches } from "./features/launch/launchQueue";
import { setAppReady } from "./features/splash/phase";
import { Splash } from "./features/splash/Splash";
import { RecoveryCodeHost } from "./features/vault/recoveryCode";
import type { LockReason } from "./features/vault/UnlockScreen";
import { t, useLang } from "./i18n";
import { Announcer } from "./ui/a11y";
import { MotionRoot } from "./ui/motion";
import { Dialog } from "./ui/Dialog";
import { TitleBar, WindowEdge } from "./ui/TitleBar";
import { LoadFailed, toast, toastError, Toaster } from "./ui/Toast";
import { TooltipHost } from "./ui/Tooltip";

const shellChunk = import("./app/Shell");
const Shell = lazy(() => shellChunk.then((m) => ({ default: m.Shell })));
const UnlockScreen = lazy(() => import("./features/vault/UnlockScreen").then((m) => ({ default: m.UnlockScreen })));
const QaLock = lazy(() => import("./features/qa/QaLock").then((m) => ({ default: m.QaLock })));
const QaStrip = lazy(() => import("./features/qa/QaMarks").then((m) => ({ default: m.QaStrip })));
const DonateDialog = lazy(() => import("./features/donate/DonateDialog").then((m) => ({ default: m.DonateDialog })));
const HallOfFameDialog = lazy(() => import("./features/hallOfFame/HallOfFameDialog").then((m) => ({ default: m.HallOfFameDialog })));

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <MotionRoot>
        <Root />
        <Toaster />
        <Splash />
        <WindowEdge />
        <TooltipHost />
        <Announcer />
      </MotionRoot>
    </QueryClientProvider>
  );
}

function Root() {
  const qc = useQueryClient();
  const vault = useVault();
  const settings = useSettings();
  const caps = usePlatformCaps();
  const qa = useQaStatus(QA_BUILD);
  const setSettings = useSetSettings();
  const dark = useTheme(settings.data);
  const [lockReason, setLockReason] = useState<LockReason>("start");
  const [islandSlot, setIslandSlot] = useState<HTMLDivElement | null>(null);
  const [donating, setDonating] = useState<boolean | null>(null);
  const [hallOfFame, setHallOfFame] = useState<boolean | null>(null);
  const [closeAsk, setCloseAsk] = useState(false);
  const manualLockAt = useRef(0);
  const v = vault.data;
  const s = settings.data;
  useLang(s?.language);
  const unlocked = !!v && !v.locked;
  const streamer = !!s?.streamerMode;
  useEffect(() => {
    document.documentElement.dataset.os = caps.os;
  }, [caps.os]);
  useEffect(() => {
    if (streamer) document.documentElement.dataset.streamer = "";
    else delete document.documentElement.dataset.streamer;
  }, [streamer]);

  const markLocked = () => {
    qc.setQueryData<VaultStatus>(qk.vault, (old) => old && { ...old, locked: true });
    for (const queryKey of [qk.accounts, qk.presence, ["info"], qk.favourites, qk.join, qk.privateServers, qk.discord, ["robux"], ["robuxTotals"], qk.values, ["playerValue"]]) qc.removeQueries({ queryKey });
    resetLaunches();
  };

  const refresh = () => void qc.invalidateQueries({ predicate: (q) => q.queryKey[0] !== qk.background[0] });

  const lock = () => {
    manualLockAt.current = Date.now();
    setLockReason("manual");
    api.vaultLock().then(markLocked, toastError);
  };

  useEffect(() => {
    let instancesTimer: ReturnType<typeof setTimeout> | undefined;
    const subs = [
      events.onAccountsChanged(() => {
        for (const queryKey of [qk.accounts, qk.groups, qk.vault]) qc.invalidateQueries({ queryKey });
      }),
      events.onInstancesChanged(() => {
        instancesTimer ??= setTimeout(() => {
          instancesTimer = undefined;
          for (const queryKey of [qk.instances, qk.outage, qk.multi, qk.crashes, qk.activity, ["serverHistory"]]) qc.invalidateQueries({ queryKey });
        }, 150);
      }),
      events.onBulkProgress((p) => qc.setQueryData(qk.bulk, p)),
      events.onRobloxClient((c) => qc.setQueryData(qk.client, c)),
      events.onNetwork((n) => qc.setQueryData(qk.network, n)),
      events.onRemoteChanged(() => void qc.invalidateQueries({ queryKey: qk.remote })),
      events.onTunerChanged(() => void qc.invalidateQueries({ queryKey: qk.tuner })),
      events.onBenchChanged(() => void qc.invalidateQueries({ queryKey: qk.bench })),
      events.onTunerCosts(() => void qc.invalidateQueries({ queryKey: ["specs"] })),
      events.onAppUpdate((u) => qc.setQueryData(qk.appUpdate, u)),
      events.onQa((q) => qc.setQueryData(qk.qa, q)),
      events.onQaFailed((message) => toast(message, "error", true, "error")),
      events.onSettingsChanged(() => void qc.invalidateQueries({ queryKey: qk.settings })),
      events.onCloseAt(() => void qc.invalidateQueries({ queryKey: qk.closeAt })),
      events.onPlayAgain(() => void import("./features/dashboard/playAgain").then((m) => m.playAllAgain(qc))),
      events.onCloseAsk(() => setCloseAsk(true)),
      events.onAway(() => void qc.invalidateQueries({ queryKey: qk.away })),
      events.onNotice((n) => toast(n.message, n.error ? "error" : "ok", n.error, n.error ? "error" : "notification")),
      events.onVaultLocked(() => {
        if (Date.now() - manualLockAt.current > 8000) setLockReason("idle");
        markLocked();
        qc.invalidateQueries({ queryKey: qk.vault });
      }),
    ];
    return () => {
      clearTimeout(instancesTimer);
      subs.forEach((p) => p.then((un) => un()));
    };
  }, [qc]);

  useActivity(unlocked);

  useEffect(() => {
    let keys = false;
    const key = () => void (keys = true);
    const pointer = () => void (keys = false);
    const lost = () =>
      requestAnimationFrame(() => {
        if (!keys || document.activeElement !== document.body) return;
        const to =
          document.querySelector<HTMLElement>("dialog[open]") ??
          [...document.querySelectorAll<HTMLElement>("main")].find((el) => el.getClientRects().length > 0) ??
          document.querySelector<HTMLElement>("main");
        to?.setAttribute("tabindex", "-1");
        to?.focus({ preventScroll: true });
      });
    window.addEventListener("keydown", key, true);
    window.addEventListener("pointerdown", pointer, true);
    window.addEventListener("focusout", lost);
    return () => {
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("pointerdown", pointer, true);
      window.removeEventListener("focusout", lost);
    };
  }, []);

  const keyHandlersRef = useRef({ unlocked, mode: v?.mode, refresh, lock });
  keyHandlersRef.current = { unlocked, mode: v?.mode, refresh, lock };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      if ((ctrl && k === "r") || e.key === "F5") e.preventDefault();
      const cur = keyHandlersRef.current;
      if (e.key === "F5" && cur.unlocked) cur.refresh();
      if (ctrl && k === "l" && cur.unlocked && cur.mode === "master") {
        e.preventDefault();
        cur.lock();
      }
    };
    const onMenu = (e: MouseEvent) => {
      if (import.meta.env.PROD && !(e.target instanceof Element && e.target.closest("input, textarea, .selectable"))) e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("contextmenu", onMenu);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("contextmenu", onMenu);
    };
  }, []);

  const failed = vault.error ?? settings.error ?? (QA_BUILD ? qa.error : null);
  const firstLoadDone = !!failed || (!!v && !!s);
  useEffect(() => {
    if (firstLoadDone) void shellChunk.then(setAppReady, setAppReady);
  }, [firstLoadDone]);

  return (
    <div className="app">
      <TitleBar
        islandSlot={setIslandSlot}
        start={<AppMenu unlocked={unlocked} vaultMode={v?.mode} onRefresh={refresh} onDonate={() => setDonating(true)} onHallOfFame={() => setHallOfFame(true)} />}
        tools={
          <TitleTools
            dark={dark}
            onRefresh={unlocked && s?.advancedMode ? refresh : undefined}
            onToggleTheme={s ? () => setSettings.mutate({ theme: dark ? "light" : "dark" }) : undefined}
            onLock={unlocked && v.mode === "master" ? lock : undefined}
            vaultMode={unlocked ? v.mode : undefined}
            sideTabs={s?.tabLayout === "side"}
            onToggleTabs={unlocked && s?.advancedMode ? () => setSettings.mutate({ tabLayout: s.tabLayout === "side" ? "top" : "side" }) : undefined}
            streamer={streamer}
            onToggleStreamer={unlocked && (s?.advancedMode || streamer) ? () => setSettings.mutate({ streamerMode: !streamer }) : undefined}
          />
        }
      />
      {QA_BUILD && (
        <Suspense fallback={null}>
          <QaStrip />
        </Suspense>
      )}
      {s && !failed && !unlocked && <PublicNetworkBanner settings={s} />}
      {failed ? (
        <LoadFailed title={t("app.startFailed")} error={failed} onRetry={() => qc.invalidateQueries()} />
      ) : !v || !s || (QA_BUILD && !qa.data) ? (
        <div className="flex-1" />
      ) : qa.data?.locked ? (
        <Suspense fallback={<div className="flex-1" />}>
          <QaLock status={qa.data} />
        </Suspense>
      ) : v.locked ? (
        <Suspense fallback={<div className="flex-1" />}>
          <UnlockScreen status={v} reason={lockReason} />
        </Suspense>
      ) : (
        <Suspense fallback={<div className="flex-1" />}>
          <Shell vault={v} settings={s} islandSlot={islandSlot} onLock={v.mode === "master" ? lock : undefined} />
        </Suspense>
      )}
      <RecoveryCodeHost unlocked={unlocked} />
      {donating !== null && (
        <Suspense>
          <DonateDialog open={donating} onClose={() => setDonating(false)} />
        </Suspense>
      )}
      {hallOfFame !== null && (
        <Suspense>
          <HallOfFameDialog open={hallOfFame} onClose={() => setHallOfFame(false)} />
        </Suspense>
      )}
      <CloseAskDialog open={closeAsk} onClose={() => setCloseAsk(false)} />
    </div>
  );
}

function CloseAskDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const textId = useId();
  const answer = (f: () => Promise<void>) => {
    onClose();
    f().catch(toastError);
  };
  return (
    <Dialog open={open} onClose={onClose} title={t("app.closeAsk.title")} width={440} describedBy={textId}>
      <div id={textId} className="dlg-body text-fg-2">{t("app.closeAsk.text")}</div>
      <div className="dlg-foot">
        <button type="button" className="btn btn-danger" onClick={() => answer(api.appQuit)}>{t("app.closeAsk.quit")}</button>
        <button type="button" className="btn btn-primary" onClick={() => answer(api.windowToTray)} data-autofocus>{t("app.closeAsk.keep")}</button>
      </div>
    </Dialog>
  );
}

function useActivity(enabled: boolean) {
  useEffect(() => {
    if (!enabled) return;
    let last = 0;
    const ping = () => {
      const now = Date.now();
      if (now - last < 30_000) return;
      last = now;
      api.appActivity().catch(() => {});
    };
    const types = ["pointerdown", "pointermove", "keydown", "wheel"] as const;
    types.forEach((t) => window.addEventListener(t, ping, { passive: true, capture: true }));
    return () => types.forEach((t) => window.removeEventListener(t, ping, { capture: true }));
  }, [enabled]);
}
