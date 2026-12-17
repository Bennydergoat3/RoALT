import { Activity, Component, createElement, lazy, startTransition, Suspense, use, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, ViewTransition, type ComponentProps, type ComponentType, type ReactNode, type ViewTransitionProps } from "react";
import { createPortal } from "react-dom";
import { useQueryClient } from "@tanstack/react-query";
import { LoadFailed, toast, toastError } from "../ui/Toast";
import { api, debugLog, events, type AccountSummary, type Favourite, type Instance, type LaunchTarget, type SameServer, type Settings, type VaultStatus } from "../api";
import { prefetchView, qk, useAccounts, useGroups, useInstances, usePlatformCaps, useSetSettings } from "../data";
import { viewTransitionsDisabled } from "./platform";
import { t } from "../i18n";
import type { Tab as AddTab } from "../features/accounts/AddAccountDialog";
import { SignInAgainHost } from "../features/accounts/SignInAgainDialog";
import { DashboardView } from "../features/dashboard/DashboardView";
import { useHomeTabs, useSectionOrder } from "../features/dashboard/homeLayout";
import { favouriteAccountIds } from "../features/launch/Favourites";
import { LaunchFlight } from "../features/launch/LaunchButton";
import { lastLaunchAccount, setSessionFps } from "../features/launch/launchQueue";
import { isLive, isRunning } from "../features/launch/Running";
import { draftFor, EMPTY_DRAFT, type Draft } from "../features/launch/target";
import type { SettingsArea } from "../features/settings/areas";
import { jumpTo } from "../features/settings/jumpTo";
import { SeasonSnow } from "../features/season/Snow";
import { useSplashPhase } from "../features/splash/phase";
import { markSeenThisRun, onReplay, opensOnItsOwn, REPLAY_BUILD, seenThisRun, useOnboardingOpen } from "../features/onboarding/replay";
import { overlayOpen } from "../ui/a11y";
import { whenIdle } from "../ui/idle";
import { Island } from "../ui/island/Island";
import type { IslandLeaf, IslandModel } from "../ui/island/model";
import { markViewEntering, motionPreference, pourFromLastPress, useMotionOff } from "../ui/motion";
import { Divider, usePanelWidth } from "../ui/Resizer";
import { readStored, writeStored } from "../ui/stored";
import type { SimpleAsk, SimpleTab } from "../features/simple/SimpleView";
import { AdvancedToggle } from "./AdvancedToggle";
import { LiveActivities } from "./LiveActivities";
import { MAIN_SECTIONS, requestNavigation, SECTION_ICON, SECTION_VIEW, SHORTCUT_VIEW, shortcutFor, TOOL_SECTIONS, useNavigationRequests, VIEW_NAME, type BrowseRequest, type Request, type Section, type View } from "./navigation";

const viewChunks: (() => Promise<unknown>)[] = [];
function lazyView<M, C extends ComponentType<any>>(load: () => Promise<M>, pick: (m: M) => C) {
  let view: C | null = null;
  let loading: Promise<void> | null = null;
  const fetchView = () => load().then((m) => void (view = pick(m)));
  const visit = () => (loading ??= fetchView());
  const preload = () =>
    (loading ??= fetchView().catch((e: unknown) => {
      loading = null;
      throw e;
    }));
  viewChunks.push(preload);
  return (props: ComponentProps<C>) => {
    if (!view) use(visit());
    return createElement(view!, props);
  };
}
const AccountsView = lazyView(() => import("../features/accounts/AccountsView"), (m) => m.AccountsView);
const BrowseView = lazyView(() => import("../features/browse/BrowseView"), (m) => m.BrowseView);
const DebugView = lazyView(() => import("../features/debug/DebugView"), (m) => m.DebugView);
const DiscordView = lazyView(() => import("../features/discord/DiscordView"), (m) => m.DiscordView);
const LaunchView = lazyView(() => import("../features/launch/LaunchView"), (m) => m.LaunchView);
const ModsView = lazyView(() => import("../features/mods/ModsView"), (m) => m.ModsView);
const MonitorView = lazyView(() => import("../features/monitor/MonitorView"), (m) => m.MonitorView);
const ServersView = lazyView(() => import("../features/servers/ServersView"), (m) => m.ServersView);
const CrashesView = lazyView(() => import("../features/crashes/CrashesView"), (m) => m.CrashesView);
const SettingsView = lazyView(() => import("../features/settings/SettingsView"), (m) => m.SettingsView);
const SimpleView = lazyView(() => import("../features/simple/SimpleView"), (m) => m.SimpleView);
const OfferDialog = lazy(() => import("../features/simple/OfferDialog"));
const CommandPalette = lazy(() => import("./CommandPalette"));
const Onboarding = lazy(() => import("../features/onboarding/Onboarding").then((m) => ({ default: m.Onboarding })));
const Tour = lazy(() => import("../features/onboarding/Tour").then((m) => ({ default: m.Tour })));
const AddAccountDialog = lazy(() => import("../features/accounts/AddAccountDialog").then((m) => ({ default: m.AddAccountDialog })));
const AccountRail = lazy(() => import("../features/dashboard/AccountRail").then((m) => ({ default: m.AccountRail })));

const LATER_FONTS: readonly (readonly [font: string, sample: string])[] = [
  ['1em "Geist Mono Variable"', "0"],
  ['1em "Geist Variable"', "Ж"],
  ['1em "Geist Variable"', "ạ"],
];

const motionIsOff = () => motionPreference() === "off";

function ViewStage({ still, children, ...pour }: ViewTransitionProps & { still: boolean }) {
  return still || viewTransitionsDisabled() ? children : <ViewTransition {...pour}>{children}</ViewTransition>;
}

const WARM_VIEWS: readonly View[] = ["launch", "servers", "monitor", "mods", "discord", "crashes", "debug"];
const VIEW_ORDER: readonly View[] = ["dashboard", "accounts", "launch", "browse", "servers", "monitor", "mods", "discord", "crashes", "debug", "settings"];
const MAX_KEPT_VIEWS = 6;

let warmed = false;

class Quiet extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(e: unknown) {
    debugLog("warn", `warm-up render failed: ${e instanceof Error ? (e.stack ?? e.message) : String(e)}`);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

function WarmUp({ draw, mods, skip }: { draw: (v: View) => ReactNode; mods: boolean; skip: readonly View[] }) {
  const views = useMemo(() => WARM_VIEWS.filter((v) => (mods || v !== "mods") && !skip.includes(v)), [mods, skip]);
  const [at, setAt] = useState(() => (warmed ? views.length : -1));
  useEffect(() => {
    if (at >= views.length) {
      warmed = true;
      return;
    }
    if (at >= 0) return whenIdle(() => setAt(at + 1), 2000);
    let live = true;
    const stop = whenIdle(() => void Promise.all(viewChunks.map((l) => l())).then(() => live && setAt(0), () => {}));
    return () => {
      live = false;
      stop();
    };
  }, [at, views.length]);
  const v = views[at];
  return v ? (
    <Activity mode="hidden">
      <Quiet key={v}>
        <Suspense fallback={null}>{draw(v)}</Suspense>
      </Quiet>
    </Activity>
  ) : null;
}

function SimpleIsland({ tab, setTab, live }: { tab: SimpleTab; setTab: (t: SimpleTab) => void; live: ReactNode }) {
  const instances = useInstances().data ?? [];
  const runningCount = instances.filter(isRunning).length || undefined;
  const simpleLeaf = (id: SimpleTab, icon: IslandLeaf["icon"], shortcut: View, count?: number): IslandLeaf => ({
    id, icon, count, label: t(SIMPLE_NAME[id]), shortcut: shortcutFor(shortcut), current: tab === id, alwaysNamed: true, onSelect: () => setTab(id),
  });
  const simpleModel: IslandModel = {
    label: t("app.sections"),
    main: [],
    mainOrder: { ids: [], onOrder: () => {} },
    groups: [],
    end: [simpleLeaf("play", "play", "launch"), simpleLeaf("running", "grid", "dashboard", runningCount), simpleLeaf("settings", "settings", "settings")],
  };
  return <Island key="false" model={simpleModel} live={live} />;
}

function SideAccountRail({ width, accounts, home, onHome, onOpen, onAdd }: {
  width: number;
  accounts: AccountSummary[];
  home: ReturnType<typeof useHomeTabs>;
  onHome: boolean;
  onOpen: () => void;
  onAdd: () => void;
}) {
  const instances = useInstances().data ?? [];
  return (
    <Suspense fallback={null}>
      <AccountRail width={width} accounts={accounts} instances={instances} home={home} onHome={onHome} onOpen={onOpen} onAdd={onAdd} />
    </Suspense>
  );
}

const SIMPLE_NAME = { play: "app.nav.launch", running: "simple.running", settings: "app.nav.settings" } as const;
const MAIN = ".stage main";
let askSeq = 0;

function focusIn(selector: string) {
  const els = document.querySelectorAll<HTMLElement>(selector);
  const el = [...els].find((node) => node.getClientRects().length > 0);
  if (!el) return false;
  if (el.matches("main")) el.setAttribute("tabindex", "-1");
  el.focus({ preventScroll: true });
  if (el instanceof HTMLInputElement) el.select();
  return true;
}

const SAME_SERVER_KEY = "roalt.sameServer";
const SAME_SERVERS: readonly SameServer[] = ["off", "pickFirst", "followFirst", "ownPrivate", "randomPublic", "closest", "mostFull", "mostEmpty"];
function readSameServer(): SameServer {
  const raw = readStored(SAME_SERVER_KEY);
  return SAME_SERVERS.includes(raw as SameServer) ? (raw as SameServer) : "off";
}

export function Shell({ vault, settings, islandSlot, onLock }: { vault: VaultStatus; settings: Settings; islandSlot: HTMLElement | null; onLock?: () => void }) {
  const nav = usePanelWidth("nav", 228, 180, 320);
  const caps = usePlatformCaps();
  const qc = useQueryClient();
  const accounts = useAccounts();
  const groups = useGroups();
  const [view, setView] = useState<View>("dashboard");
  const [keptViews, setKeptViews] = useState<View[]>(["dashboard"]);
  const lruViews = useRef<View[]>(["dashboard"]);
  const stageRef = useRef<HTMLDivElement>(null);
  const scrollMem = useRef(new Map<View, number[]>());
  const [still, setStill] = useState(motionIsOff);
  const motionOff = useMotionOff();
  const [area, setArea] = useState<SettingsArea | null>(null);
  const [group, setGroup] = useState<number | null>(null);
  const [selected, setSelected] = useState<number | null>(null);
  const [picked, setPicked] = useState<number[]>(() => {
    const id = lastLaunchAccount();
    return id === null ? [] : [id];
  });
  const [sameServer, setSameServerState] = useState<SameServer>(readSameServer);
  const setSameServer = (next: SameServer) => {
    setSameServerState(next);
    writeStored(SAME_SERVER_KEY, next);
  };
  const [draft, setDraft] = useState<Draft>(EMPTY_DRAFT);
  const homeTabs = useHomeTabs(accounts.data);
  const [sectionOrder, setSectionOrder] = useSectionOrder();
  const [serversPlace, setServersPlace] = useState<number | null>(null);
  const [browseAsk, setBrowseAsk] = useState<(BrowseRequest & { n: number }) | null>(null);
  const [adding, setAdding] = useState(false);
  const [addOn, setAddOn] = useState<AddTab>("login");
  const [palette, setPalette] = useState(false);
  const phase = useSplashPhase();
  const setSettings = useSetSettings({ quiet: true });
  const [onboarding, setOnboarding] = useOnboardingOpen(phase === "gone" && !!accounts.data, () => opensOnItsOwn(REPLAY_BUILD, settings.onboarded, accounts.data?.length ?? 0, seenThisRun()));
  const [touring, setTouring] = useState(false);
  useEffect(() => onReplay(() => setOnboarding(true)), [setOnboarding]);
  useEffect(() => {
    if (onboarding && REPLAY_BUILD) markSeenThisRun();
  }, [onboarding]);
  const focusNext = useRef<{ view: View; to: string } | null>(null);
  const wanted = useRef<View>(view);
  const known = useRef<Set<number> | null>(null);
  const seeded = useRef<number | null>(null);
  const advanced = settings.advancedMode;
  const { mutate: saveMode } = useSetSettings();
  const [tab, setTab] = useState<SimpleTab>("play");
  const [simpleAsk, setSimpleAsk] = useState<SimpleAsk | null>(null);
  const [offer, setOffer] = useState<{ request: Request; open: boolean } | null>(null);
  const onceAdvanced = useRef<Request | null>(null);
  const setAdvanced = (on: boolean, then: Request | null = null) => {
    onceAdvanced.current = then;
    setSimpleAsk(null);
    setOffer(null);
    saveMode({ advancedMode: on });
  };
  const simplePlay = (link?: LaunchTarget) => {
    setTab("play");
    setSimpleAsk({ n: ++askSeq, link });
  };
  const viewName = t(advanced ? VIEW_NAME[view] : SIMPLE_NAME[tab]);

  useEffect(() => {
    document.title = `${viewName} · RoALT`;
  }, [viewName]);

  useEffect(() => {
    if (!advanced) return;
    const load = () => {
      viewChunks.forEach((l) => void l());
      LATER_FONTS.forEach(([font, sample]) => void document.fonts?.load(font, sample).catch(() => {}));
    };
    return whenIdle(load, 3000, 1000);
  }, [advanced]);

  useEffect(() => {
    if (!accounts.data) return;
    const ids = new Set(accounts.data.map((a) => a.id));
    if (known.current && [...ids].some((id) => !known.current?.has(id))) qc.invalidateQueries({ queryKey: qk.headshots });
    known.current = ids;
    const valid = accounts.data.filter((a) => a.status === "valid");
    if (valid.length === 1) {
      const only = valid[0].id;
      setPicked((prev) => (prev.some((id) => valid.some((a) => a.id === id)) ? prev : [only]));
    }
  }, [accounts.data, qc]);

  const go = (next: View, opts: { focus?: string } = {}) => {
    if (next === view && next === wanted.current) {
      if (opts.focus) focusIn(opts.focus);
      return;
    }
    focusNext.current = opts.focus ? { view: next, to: opts.focus } : null;
    if (next === wanted.current) return;
    const curStage = stageRef.current;
    if (curStage && view !== "browse") {
      const tops = [...curStage.querySelectorAll<HTMLElement>("main, .scroll")]
        .filter((el) => el.getClientRects().length > 0)
        .map((el) => el.scrollTop);
      scrollMem.current.set(view, tops);
    }
    wanted.current = next;
    markViewEntering();
    prefetchView(qc, next);
    pourFromLastPress();
    const off = motionIsOff();
    startTransition(() => {
      setView(next);
      if (next !== "browse") {
        const lru = [...lruViews.current.filter((v) => v !== next), next];
        const trimmed = lru.length > MAX_KEPT_VIEWS ? lru.slice(lru.length - MAX_KEPT_VIEWS) : lru;
        lruViews.current = trimmed;
        const stable = VIEW_ORDER.filter((v) => trimmed.includes(v));
        setKeptViews((prev) => (prev.length === stable.length && prev.every((v, i) => v === stable[i]) ? prev : stable));
      }
      setStill(off);
      if (next !== "settings") setArea(null);
    });
  };

  useLayoutEffect(() => {
    const curStage = stageRef.current;
    const saved = scrollMem.current.get(view);
    if (curStage && saved?.length) {
      const visible = [...curStage.querySelectorAll<HTMLElement>("main, .scroll")].filter((el) => el.getClientRects().length > 0);
      visible.forEach((el, i) => {
        if (i < saved.length) el.scrollTop = saved[i]!;
      });
    }
    const next = focusNext.current;
    if (next?.view !== view) return;
    focusNext.current = null;
    focusIn(next.to);
  }, [view]);

  const openArea = (a: SettingsArea) => {
    setArea(a);
    go("settings");
  };

  const openAdd = (tab: AddTab = "login") => {
    setAddOn(tab);
    setAdding(true);
  };

  const openServers = (opts: { focus?: string } = {}) => {
    const p = draft.parsed?.text === draft.text ? draft.parsed.value : null;
    const target = p?.kind === "target" ? p.target : null;
    if (target && "placeId" in target && target.placeId !== seeded.current) {
      seeded.current = target.placeId;
      setServersPlace(target.placeId);
    }
    go("servers", opts);
  };

  const route = (r: Request, opts: { focus?: string } = {}) => {
    if (!advanced) {
      if (r.play) simplePlay(r.play);
      else if (r.setting) setOffer({ request: r, open: true });
      else if (r.view === "launch") setTab("play");
      else if (r.view === "dashboard") setTab("running");
      else if (r.view === "settings" && !r.area) setTab("settings");
      else setOffer({ request: r, open: true });
      return;
    }
    if (r.view === "settings" && r.area) return openArea(r.area);
    if (r.browse) setBrowseAsk({ ...r.browse, n: ++askSeq });
    if (r.play) setDraft(draftFor(r.play));
    if (r.view === "servers") openServers(opts);
    else go(r.view, opts);
  };

  const handlers = useRef({ route, advanced });
  handlers.current = { route, advanced };
  useNavigationRequests(useCallback((r: Request) => handlers.current.route(r), []));

  useEffect(() => {
    const next = onceAdvanced.current;
    if (!advanced || !next) return;
    onceAdvanced.current = null;
    if (next.setting) jumpTo(next.setting);
    else handlers.current.route(next);
  }, [advanced]);

  useEffect(() => {
    const take = () =>
      void api.takePendingLink().then((target) => {
        if (target) handlers.current.route({ view: "launch", play: target });
      }, toastError);
    take();
    const un = events.onOpenLink(take);
    return () => void un.then((f) => f());
  }, []);

  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      if (overlayOpen()) return;
      if (e.target instanceof Element && e.target.closest("input:not([type=checkbox], [type=radio], [type=range], [type=button], [type=submit], [type=color]), textarea, select, [contenteditable]")) return;
      const text = e.clipboardData?.getData("text/plain").trim();
      if (!text || text.length > 2048) return;
      e.preventDefault();
      api.targetParse(text).then((v) => {
        if (v.kind === "invalid") return toast(t("app.pasteNotLink"), "error");
        if (v.kind === "unsupported") return toast(v.reason, "error");
        if (v.kind === "target") return handlers.current.route({ view: "launch", play: v.target });
        if (!handlers.current.advanced) return toast(t("app.pasteNotLink"), "error");
        setDraft({ ...EMPTY_DRAFT, text, parsed: { text, value: v } });
        handlers.current.route({ view: "launch" });
      }, toastError);
    };
    document.addEventListener("paste", onPaste);
    return () => document.removeEventListener("paste", onPaste);
  }, []);

  const keyActions = useRef({ route, openAdd, advanced, go, simplePlay });
  keyActions.current = { route, openAdd, advanced, go, simplePlay };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (overlayOpen()) return;
      const typing = e.target instanceof HTMLElement && e.target.matches("input, textarea, select, [contenteditable]");
      if (e.key === "?" && !typing && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        requestNavigation("settings", "shortcuts");
        return;
      }
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const to = SHORTCUT_VIEW[e.code];
      if (to) {
        e.preventDefault();
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        keyActions.current.route({ view: to }, { focus: MAIN });
      } else if (e.code === "Digit9") {
        e.preventDefault();
        if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
        requestNavigation("settings", "performance");
      } else if (e.code === "KeyN") {
        e.preventDefault();
        keyActions.current.openAdd();
      } else if (e.code === "KeyK") {
        e.preventDefault();
        setPalette(true);
      } else if (e.code === "KeyF") {
        e.preventDefault();
        if (focusIn(".stage main [data-find], #settings-search, #account-filter")) return;
        if (keyActions.current.advanced) keyActions.current.go("accounts", { focus: "#account-filter" });
        else keyActions.current.simplePlay();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const failed = accounts.error ?? groups.error;
  if (failed) return <LoadFailed error={failed} busy={accounts.isFetching || groups.isFetching} onRetry={() => { accounts.refetch(); groups.refetch(); }} />;
  if (!accounts.data || !groups.data) return <div className="flex-1" />;

  const showAll = () => {
    go("accounts");
    setGroup(null);
  };
  const launchAs = (ids: number[]) => {
    const currentInstances = qc.getQueryData<Instance[]>(qk.instances) ?? [];
    const live = new Set(currentInstances.filter(isLive).map((i) => i.accountId));
    const valid = ids.filter((id) => !live.has(id) && accounts.data?.some((a) => a.id === id && a.status === "valid"));
    if (valid.length < ids.length) toast(t("app.leftOut", { count: ids.length - valid.length }));
    if (!valid.length) return;
    setPicked(valid);
    if (advanced) go("launch");
    else simplePlay();
  };
  const pickFavourite = (f: Favourite) => {
    setDraft(draftFor(f.target, f.id, f.name));
    const valid = favouriteAccountIds(f, accounts.data ?? []).filter((id) => accounts.data?.some((a) => a.id === id && a.status === "valid"));
    if (valid.length) setPicked(valid);
    if (!advanced) return simplePlay(f.target);
    if (f.options.sameServer) setSameServer(f.options.sameServer);
    if (f.options.fpsCap) setSessionFps(f.options.fpsCap);
    go("launch");
  };

  const leaf = (s: Section): IslandLeaf => {
    const v = SECTION_VIEW[s];
    return {
      id: s,
      icon: SECTION_ICON[s],
      label: t(VIEW_NAME[v]),
      shortcut: shortcutFor(v),
      current: view === v,
      count: s === "accounts" && accounts.data!.length > 0 ? accounts.data!.length : undefined,
      onSelect: () => (s === "servers" ? openServers() : s === "accounts" ? showAll() : go(v)),
    };
  };
  const toolSections = caps.mods ? TOOL_SECTIONS : TOOL_SECTIONS.filter((s) => s !== "mods");
  const model: IslandModel = {
    label: t("app.sections"),
    main: MAIN_SECTIONS.map(leaf),
    mainOrder: { ids: sectionOrder, onOrder: setSectionOrder },
    groups: [
      { id: "tools", icon: "tools", label: t("app.nav.moreTools"), children: toolSections.map(leaf), order: { ids: sectionOrder, onOrder: setSectionOrder } },
    ],
    end: [
      {
        id: "settings",
        icon: "settings",
        label: t("app.nav.settings"),
        shortcut: shortcutFor("settings"),
        current: view === "settings",
        onSelect: () => requestNavigation("settings"),
      },
    ],
  };

  const drawView = (v: View) =>
    v === "dashboard" ? (
      <DashboardView
        accounts={accounts.data}
        home={homeTabs}
        onAdd={() => openAdd()}
        onImport={() => openAdd("many")}
        onAccounts={showAll}
        onPickFavourite={pickFavourite}
      />
    ) : v === "accounts" ? (
      <AccountsView
        accounts={accounts.data}
        groups={groups.data}
        density={settings.density}
        vaultMode={vault.mode}
        clipboardSeconds={settings.clipboardClearSeconds}
        group={group}
        setGroup={setGroup}
        selected={selected}
        setSelected={setSelected}
        onAdd={() => openAdd()}
        onLaunch={launchAs}
      />
    ) : v === "launch" ? (
      <LaunchView
        accounts={accounts.data}
        picked={picked}
        setPicked={setPicked}
        sameServer={sameServer}
        setSameServer={setSameServer}
        draft={draft}
        setDraft={setDraft}
        onAdd={() => openAdd()}
        onServers={openServers}
        onPickFavourite={pickFavourite}
        onHome={() => go("dashboard")}
        onAccounts={showAll}
        onSettings={() => jumpTo("client")}
      />
    ) : v === "browse" ? (
      <BrowseView accounts={accounts.data} ask={browseAsk} />
    ) : v === "servers" ? (
      <ServersView
        accounts={accounts.data}
        picked={picked}
        setPicked={setPicked}
        place={serversPlace}
        setPlace={setServersPlace}
      />
    ) : v === "monitor" ? (
      <MonitorView accounts={accounts.data} />
    ) : v === "discord" ? (
      <DiscordView />
    ) : v === "mods" ? (
      <ModsView />
    ) : v === "crashes" ? (
      <CrashesView />
    ) : v === "debug" ? (
      <DebugView />
    ) : (
      <SettingsView area={area} />
    );

  const side = advanced && settings.tabLayout === "side";
  return (
    <div className="shell">
      <span className="sr-only" aria-live="polite">{viewName}</span>
      {phase !== "play" && <SeasonSnow />}
      {islandSlot &&
        phase !== "play" &&
        createPortal(
          <>
            {advanced ? (
              <Island key="true" model={model} live={<LiveActivities accounts={accounts.data} settings={settings} onPick={launchAs} />} />
            ) : (
              <SimpleIsland tab={tab} setTab={setTab} live={<LiveActivities accounts={accounts.data} settings={settings} onPick={launchAs} />} />
            )}
            <AdvancedToggle on={advanced} onChange={setAdvanced} />
          </>,
          islandSlot,
        )}
      <LaunchFlight />
      {side && (
        <>
          <SideAccountRail
            width={nav.width}
            accounts={accounts.data}
            home={homeTabs}
            onHome={view === "dashboard"}
            onOpen={() => go("dashboard")}
            onAdd={() => openAdd()}
          />
          <Divider panel={nav} side="left" label={t("app.sidebarWidth")} />
        </>
      )}
      <div ref={stageRef} className="stage">
        <Suspense fallback={null}>
          {advanced ? (
            <>
              {keptViews.map((v) => (
                <Activity key={v} mode={v === view ? "visible" : "hidden"}>
                  <ViewStage still={still} enter={touring ? "none" : "view-in"} exit={touring || motionOff ? "none" : "view-out"} update="none" default="none">
                    {drawView(v)}
                  </ViewStage>
                </Activity>
              ))}
              {view === "browse" && (
                <ViewStage key="browse" still={still} enter={touring ? "none" : "view-in"} exit={touring || motionOff ? "none" : "view-out"} update="none" default="none">
                  {drawView("browse")}
                </ViewStage>
              )}
            </>
          ) : (
            <ViewStage key="simple" still={still} enter={touring ? "none" : "view-in"} exit={touring || motionOff ? "none" : "view-out"} update="none" default="none">
              <SimpleView tab={tab} setTab={setTab} ask={simpleAsk} accounts={accounts.data} picked={picked} setPicked={setPicked} onAdd={() => openAdd()} onAdvanced={() => setAdvanced(true)} />
            </ViewStage>
          )}
        </Suspense>
      </div>
      {advanced && <WarmUp draw={drawView} mods={caps.mods} skip={keptViews} />}
      {offer && (
        <Suspense fallback={null}>
          <OfferDialog request={offer.request} open={offer.open} onClose={() => setOffer({ ...offer, open: false })} onAdvanced={() => setAdvanced(true, offer.request)} />
        </Suspense>
      )}

      {onboarding && (
        <Suspense fallback={null}>
          <Onboarding
            open={onboarding}
            settings={settings}
            accounts={accounts.data}
            onAdd={openAdd}
            onFinish={(tour) => {
              setOnboarding(false);
              if (!settings.onboarded) setSettings.mutate({ onboarded: true });
              setTouring(tour);
            }}
          />
        </Suspense>
      )}
      {touring && (
        <Suspense fallback={null}>
          <Tour simple={!advanced} onClose={() => setTouring(false)} />
        </Suspense>
      )}
      {palette && (
        <Suspense fallback={null}>
          <CommandPalette accounts={accounts.data} onClose={() => setPalette(false)} onView={(view) => route({ view })} onPickFavourite={pickFavourite} onAdd={() => openAdd()} onLock={onLock} />
        </Suspense>
      )}
      <SignInAgainHost />
      {adding && (
        <Suspense fallback={null}>
          <AddAccountDialog
            open={adding}
            startOn={addOn}
            firstRun={accounts.data.length === 0}
            group={advanced && view === "accounts" ? group : null}
            onClose={() => setAdding(false)}
            onAdded={(a, into) => {
              if (accounts.data.length === 0) {
                setPicked([a.id]);
                return;
              }
              if (!advanced) {
                setPicked([...picked, a.id]);
                return;
              }
              if (into !== null && into === group) go("accounts");
              else showAll();
              setSelected(a.id);
            }}
          />
        </Suspense>
      )}
    </div>
  );
}
