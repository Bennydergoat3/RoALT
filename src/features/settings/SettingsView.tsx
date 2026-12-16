import "./settings.css";
import { createContext, memo, useCallback, useContext, useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState, type ComponentType, type ReactNode, type RefObject } from "react";
import { AnimatePresence, motion } from "motion/react";
import { SECTION_ICON, SECTION_VIEW, useNavigationRequests, VIEW_NAME, type Section, type View } from "../../app/navigation";
import { t } from "../../i18n";
import { rovingKeys } from "../../ui/a11y";
import { Segmented } from "../../ui/controls";
import { Input } from "../../ui/Field";
import { Icon, type IconName } from "../../ui/Icon";
import { whenIdle } from "../../ui/idle";
import { Collapse, ListPresence, prefersReducedMotion, RISE, SPRING, TWEEN } from "../../ui/motion";
import { useStored } from "../../ui/stored";
import { BenchPanel, GameRulesPanel, PERFORMANCE_RENDERERS, PresetsPanel, ReviewProvider, SharePanel } from "../performance/panels";
import { OsChecksPanel } from "../performance/OsChecks";
import { CapacityPanel } from "../performance/Capacity";
import { RemotePanel } from "../remote/RemotePanel";
import { AREAS, type Panel, type SettingsArea } from "./areas";
import { GOALS } from "./goals";
import { drawForGlide, jumpTo, requestJump, useDrawRest } from "./jump";
import { EntryRow, Renderers, RowsScope, SearchHits, useCtx, useScopeCtx, type RowRenderers } from "./kit/SettingRow";
import { SettingSection } from "./kit/SettingSection";
import { dyn, entry, shown, type Entry } from "./registry";
import { keyOf, placeNames, search, type HitGroup } from "./search";
import { ReleaseChannelRow, ReplayTourRow, RequestsRow, SelfUpdateRow, SupportRow, VerifyCopyRow, VersionRow } from "./rows/about";
import { AccentRow, BackgroundRow, LookRow, LookShareRow, MotionRow, SoundRow, ThemeRow, ThemesRow } from "./rows/appearance";
import { AutoBackupRow, BackupRow, BrowserDataRow, CleanLogsRow, ConfigRow, DataFolderRow } from "./rows/data";
import { BreakerRow, ClientCard, CloseAtRow, MultiRow, ShutdownRow } from "./rows/launching";
import { EncryptionRow, MacPermissionsRow, MasterPasswordRow, PublicNetworkRow, RecoveryCodeRow, VaultActivityRow } from "./rows/security";
import { DevApiRow, McpRow, RelayRow } from "./rows/developer";
import { ShortcutsTable } from "./rows/shortcuts";

export const RENDERERS: RowRenderers = {
  ...PERFORMANCE_RENDERERS,
  multi: MultiRow,
  mcp: McpRow,
  devApi: DevApiRow,
  relay: RelayRow,
  breaker: BreakerRow,
  shutdown: ShutdownRow,
  closeAt: CloseAtRow,
  client: ClientCard,
  theme: ThemeRow,
  themes: ThemesRow,
  look: LookRow,
  lookShare: LookShareRow,
  accent: AccentRow,
  background: BackgroundRow,
  sounds: SoundRow,
  motion: MotionRow,
  encryption: EncryptionRow,
  masterPassword: MasterPasswordRow,
  recoveryCode: RecoveryCodeRow,
  publicNetworks: PublicNetworkRow,
  macPermissions: MacPermissionsRow,
  vaultActivity: VaultActivityRow,
  dataFolder: DataFolderRow,
  backup: BackupRow,
  config: ConfigRow,
  autoBackup: AutoBackupRow,
  cleanLogs: CleanLogsRow,
  browserData: BrowserDataRow,
  selfUpdate: SelfUpdateRow,
  releaseChannel: ReleaseChannelRow,
  version: VersionRow,
  support: SupportRow,
  replayTour: ReplayTourRow,
  verifyCopy: VerifyCopyRow,
  requests: RequestsRow,
};

const isRow = (e: Entry) => e.place.view === "settings" && (e.control.kind !== "action" || e.id in RENDERERS);

const VIEW_ICON = Object.fromEntries((Object.keys(SECTION_VIEW) as Section[]).map((s) => [SECTION_VIEW[s], SECTION_ICON[s]])) as Partial<Record<View, IconName>>;

type Find = { q: string; found: HitGroup[] | null };
const NO_FIND: Find = { q: "", found: null };

type By = "areas" | "goals";

const FIRST: Record<By, string> = { areas: `${AREAS[0].id}/0`, goals: `goal/${GOALS[0].id}` };

const LINE_PX = 120;
const ABOVE_ALL_PX = 1_000_000;
const IO_ROUNDING_PX = 2;

function lastOf<T>(items: T[], ok: (item: T) => boolean) {
  for (let i = items.length - 1; i >= 0; i--) if (ok(items[i])) return items[i];
}

function KeysPanel({ block }: { block?: string }) {
  return (
    <SettingSection sub label="settings.group.ownKeys" block={block}>
      <ShortcutsTable />
    </SettingSection>
  );
}
const PANELS: Record<Panel, ComponentType<{ block?: string }>> = { presets: PresetsPanel, bench: BenchPanel, capacity: CapacityPanel, windows: OsChecksPanel, share: SharePanel, gameRules: GameRulesPanel, remote: RemotePanel, keys: KeysPanel };
const panel = (name: Panel, block?: string) => {
  const Draw = PANELS[name];
  return <Draw key={name} block={block} />;
};

type Part = { block?: string; draw: () => ReactNode };

const PARTS: Record<By, Part[][]> = {
  areas: AREAS.map((a) =>
    a.groups.map((g, i) => {
      const block = i ? `${a.id}/${i}` : undefined;
      return { block, draw: () => (g.panel ? panel(g.panel, block) : <SettingSection sub label={g.label} ids={g.ids} block={block} />) };
    }),
  ),
  goals: GOALS.map((g) => [
    ...(g.top ?? []).map((p) => ({ draw: () => panel(p) })),
    ...(g.start.length ? [{ draw: () => <SettingSection sub label="settings.goals.start" ids={g.start} /> }] : []),
    ...(g.tune.length ? [{ draw: () => <SettingSection sub label="settings.goals.tune" ids={g.tune} /> }] : []),
    ...(g.end ?? []).map((p) => ({ draw: () => panel(p) })),
    ...(g.links.length
      ? [
          {
            draw: () => (
              <GoalLinks start={g.start.length > 0} links={g.links} />
            ),
          },
        ]
      : []),
  ]),
};

const CHAPTER: Record<By, (c: number) => string> = { areas: (c) => `${AREAS[c].id}/0`, goals: (c) => `goal/${GOALS[c].id}` };

function partsBefore(by: By) {
  const at = new Map<string, number>();
  let n = 0;
  PARTS[by].forEach((parts, c) => {
    at.set(CHAPTER[by](c), n);
    for (const p of parts) {
      if (p.block) at.set(p.block, n);
      n++;
    }
  });
  return { at, total: n };
}
const PLACES: Record<By, ReturnType<typeof partsBefore>> = { areas: partsBefore("areas"), goals: partsBefore("goals") };
const START: Record<By, number> = { areas: 1, goals: 1 };

function drawnFor(by: By, key: string | null) {
  const at = key === null ? undefined : PLACES[by].at.get(key);
  return at === undefined ? START[by] : Math.max(START[by], at + 1);
}

const Drawn = createContext<Record<By, number> | null>(null);

function Later({ n, by, block, children }: { n: number; by: By; block?: string; children: ReactNode }) {
  const drawn = useContext(Drawn);
  return !drawn || n < drawn[by] ? children : <section className="set-section" data-block={block} data-later={n} data-by={by} />;
}

type Drawer = { count: number; drawTo: (n: number) => void; fill: () => void };

function Drawing({ by, from, main, searching, api, drew, children }: {
  by: By;
  from: number;
  main: RefObject<HTMLElement | null>;
  searching: boolean;
  api: RefObject<Drawer | null>;
  drew: RefObject<() => void>;
  children: ReactNode;
}) {
  const [drawn, setDrawn] = useState<Record<By, number>>(() => ({ ...START, [by]: from }));
  const count = drawn[by];
  const all = count >= PLACES[by].total;
  const drawTo = useCallback((n: number) => setDrawn((d) => (n > d[by] ? { ...d, [by]: n } : d)), [by]);
  const drawAll = useCallback(() => drawTo(Infinity), [drawTo]);
  useDrawRest(all ? null : drawAll);
  const later = () => [...(main.current?.querySelectorAll<HTMLElement>(`[data-later][data-by="${by}"]`) ?? [])];
  const filling = useRef(false);
  const fill = () => {
    const el = main.current;
    if (!el || all || searching) return;
    const top = el.getBoundingClientRect().top;
    const fromView = [...el.querySelectorAll<HTMLElement>(".set-area > .set-section:not([data-later])")].filter((s) => s.getBoundingClientRect().bottom > top);
    for (const s of fromView) s.style.contentVisibility = "visible";
    const near = el.getBoundingClientRect().bottom + el.clientHeight / 2;
    const last = lastOf(later(), (p) => p.getBoundingClientRect().top < near);
    for (const s of fromView) s.style.contentVisibility = "";
    if (!last) return;
    filling.current = true;
    drawTo(Number(last.dataset.later) + 1);
  };
  useLayoutEffect(() => {
    api.current = { count, drawTo, fill };
    drew.current();
    if (!filling.current) return;
    filling.current = false;
    fill();
  });
  useLayoutEffect(fill, [by, searching]);
  useEffect(() => {
    const el = main.current;
    if (!el || all || searching) return;
    const io = new IntersectionObserver(
      (entries) => {
        const seen = entries.filter((e) => e.isIntersecting && e.target.isConnected).map((e) => Number((e.target as HTMLElement).dataset.later));
        if (seen.length) drawTo(Math.max(...seen) + 1);
      },
      { root: el, rootMargin: "0px 0px 200% 0px" },
    );
    for (const p of later()) io.observe(p);
    return () => io.disconnect();
  }, [by, all, searching]);
  useEffect(() => {
    if (all || searching) return;
    return whenIdle(() => drawTo(count + 1), 500);
  }, [count, by, all, searching, drawTo]);
  return <Drawn value={drawn}>{children}</Drawn>;
}

function blockOf(area: SettingsArea, by: By) {
  if (by === "areas") return `${area}/0`;
  const groups = AREAS.find((a) => a.id === area)!.groups;
  const row = groups.find((g) => !g.panel)?.ids[0];
  const panel = groups.find((g) => g.panel)?.panel;
  const goal = GOALS.find((g) => (row && (g.start.includes(row) || g.tune.includes(row))) || (panel && (g.top?.includes(panel) || g.end?.includes(panel))));
  return goal ? `goal/${goal.id}` : FIRST.goals;
}

let lastBlock: string | null = null;

export function SettingsView({ area }: { area?: SettingsArea | null }) {
  const ctx = useCtx();
  const main = useRef<HTMLElement>(null);
  const [by, setBy] = useStored<By>("roalt.settingsBy", (s) => (s === "goals" ? "goals" : "areas"), (v) => v);
  const [find, setFind] = useState(NO_FIND);
  const q = find.q;
  const deferred = useDeferredValue(find);
  const { q: foundQ, found } = find.found ? deferred : find;
  const groups = found?.map((g) => ({ ...g, hits: g.hits.filter((h) => shown(h.row, ctx)) })).filter((g) => g.hits.length) ?? null;
  const hits = groups?.reduce((n, g) => n + g.hits.length, 0) ?? 0;
  const first = groups?.[0]?.hits[0]?.row;
  const searching = !!groups;
  const draw = useRef<Drawer | null>(null);

  const gliding = useRef(false);
  const look = useRef(() => {});
  const column = useRef<HTMLDivElement>(null);
  const show = (key: string, glide: boolean) => {
    const el = main.current;
    const col = column.current;
    const block = el?.querySelector<HTMLElement>(`[data-block="${key}"]`);
    if (!el || !col || !block) return null;
    const smooth = glide && !prefersReducedMotion();
    const release = smooth ? drawForGlide(el, block) : () => {};
    let y = 0;
    for (let n: HTMLElement | null = block; n && n !== col; n = n.offsetParent as HTMLElement | null) y += n.offsetTop;
    const top = col.getBoundingClientRect().top - el.getBoundingClientRect().top + el.scrollTop + y - parseFloat(getComputedStyle(el).paddingTop);
    el.scrollTo({ top, behavior: smooth ? "smooth" : "instant" });
    if (!smooth) return block;
    gliding.current = true;
    const landed = () => {
      clearTimeout(timer);
      el.removeEventListener("scrollend", landed);
      release();
      gliding.current = false;
      look.current();
    };
    // A block already in place scrolls nothing, so no scrollend comes.
    const timer = setTimeout(landed, 1500);
    el.addEventListener("scrollend", landed);
    return block;
  };
  const reach = (key: string, glide: boolean) => {
    const block = show(key, glide);
    if (!block) return false;
    block.tabIndex = -1;
    block.focus({ preventScroll: true });
    return true;
  };

  const wanted = useRef<{ key: string; glide: boolean } | null>(null);
  const go = (key: string) => {
    const need = drawnFor(by, key);
    const d = draw.current;
    if (d && need <= d.count && reach(key, true)) return;
    wanted.current = { key, glide: !find.found };
    d?.drawTo(need);
    setFind(NO_FIND);
  };
  const settle = () => {
    if (wanted.current && reach(wanted.current.key, wanted.current.glide)) wanted.current = null;
  };
  const drew = useRef(settle);
  useLayoutEffect(() => {
    drew.current = settle;
    settle();
  });
  useLayoutEffect(() => {
    if (area) reach(blockOf(area, by), false);
    else if (lastBlock && lastBlock !== FIRST[by]) show(lastBlock, false);
    draw.current?.fill();
  }, []);
  useNavigationRequests((r) => {
    if (r.view !== "settings") return;
    if (r.area) go(blockOf(r.area, by));
    else if (find.found) setFind(NO_FIND);
  });

  const regroup = (next: By) => {
    setBy(next);
    setFind(NO_FIND);
    main.current?.scrollTo({ top: 0, behavior: "instant" });
  };

  return (
    <main ref={main} className="scroll flex-1 min-w-0 page">
      <Renderers value={RENDERERS}>
        <RowsScope>
          <ReviewProvider>
            <div className="set-map" data-by={by}>
              <Side main={main} gliding={gliding} look={look} by={by} onBy={regroup} searching={searching} onGo={go}>
                <Input
                  id="settings-search"
                  type="search"
                  leading="search"
                  data-find
                  aria-label={t("settings.searchLabel")}
                  placeholder={t("settings.searchPlaceholder")}
                  value={q}
                  onChange={(e) => setFind({ q: e.target.value, found: e.target.value.trim() ? search(e.target.value, ctx) : null })}
                  onKeyDown={(e) => {
                    if (e.key === "Escape" && q) {
                      e.stopPropagation();
                      setFind(NO_FIND);
                    } else if (e.key === "Enter" && first) {
                      e.preventDefault();
                      (isRow(first) ? requestJump : jumpTo)(first.id);
                    }
                  }}
                />
                <p role="status" className="sr-only">
                  {groups && (hits ? t("settings.searchCount", { count: hits }) : t("settings.searchNone", { q: foundQ.trim() }))}
                </p>
              </Side>
              <div ref={column} className="relative min-w-0">
                <h1 className={groups ? "page-title set-area-title" : "sr-only"}>{t("settings.title")}</h1>
                <Drawing by={by} from={drawnFor(by, area ? blockOf(area, by) : lastBlock)} main={main} searching={searching} api={draw} drew={drew}>
                  <AnimatePresence mode="popLayout" initial={false}>
                    <motion.div
                      key={groups ? "search" : by}
                      initial={{ opacity: 0, y: RISE.md }}
                      animate={{ opacity: 1, y: 0, transition: SPRING.smooth }}
                      exit={{ opacity: 0, transition: TWEEN.exit }}
                    >
                      {groups ? <Results q={foundQ} groups={groups} /> : <Page by={by} />}
                    </motion.div>
                  </AnimatePresence>
                </Drawing>
              </div>
            </div>
          </ReviewProvider>
        </RowsScope>
      </Renderers>
    </main>
  );
}

function Side({ main, gliding, look, by, onBy, searching, onGo, children }: {
  main: RefObject<HTMLElement | null>;
  gliding: RefObject<boolean>;
  look: RefObject<() => void>;
  by: By;
  onBy: (by: By) => void;
  searching: boolean;
  onGo: (block: string) => void;
  children: ReactNode;
}) {
  const ctx = useScopeCtx();
  const [at, setAt] = useState(lastBlock ?? FIRST[by]);
  useEffect(() => {
    const el = main.current;
    if (!el || searching) return;
    const list = () => [...el.querySelectorAll<HTMLElement>("[data-block]")];
    let marks = list();
    let nearLine: Set<Element> | undefined;
    const read = () => {
      if (gliding.current) return;
      const line = el.getBoundingClientRect().top + LINE_PX;
      if (!marks.every((m) => m.isConnected)) relist();
      const ended = el.scrollTop + el.clientHeight >= el.scrollHeight - 2;
      const reached = (m: HTMLElement) => (!nearLine || nearLine.has(m)) && m.getBoundingClientRect().top <= line;
      const key = ((ended ? marks.at(-1) : lastOf(marks, reached)) ?? marks[0])?.dataset.block;
      if (!key) return;
      lastBlock = key;
      setAt(key);
    };
    look.current = read;
    let spy: IntersectionObserver | undefined;
    let height = -1;
    const watch = () => {
      if (el.clientHeight === height) return;
      height = el.clientHeight;
      spy?.disconnect();
      nearLine = undefined;
      spy = new IntersectionObserver((entries) => {
        let moved = !nearLine;
        const seen = (nearLine ??= new Set());
        if (entries.some((e) => !e.target.isConnected)) relist();
        for (const e of entries) {
          if (e.isIntersecting === seen.has(e.target)) continue;
          moved = true;
          if (e.isIntersecting) seen.add(e.target);
          else seen.delete(e.target);
        }
        if (moved) read();
      }, { root: el, rootMargin: `${ABOVE_ALL_PX}px 0px ${LINE_PX + IO_ROUNDING_PX - height}px 0px` });
      for (const mark of marks) spy.observe(mark);
    };
    const relist = () => {
      marks = list();
      for (const mark of marks) spy?.observe(mark);
    };
    watch();
    read();
    const resized = new ResizeObserver(watch);
    resized.observe(el);
    el.addEventListener("scroll", read, { passive: true });
    return () => {
      el.removeEventListener("scroll", read);
      resized.disconnect();
      spy?.disconnect();
      look.current = () => {};
    };
  }, [main, gliding, look, by, searching]);

  const pick = (key: string) => {
    setAt(key);
    onGo(key);
  };
  const area = at.split("/")[0];
  const stop = searching ? FIRST[by] : at;
  const tab = (key: string) => (key === stop ? 0 : -1);

  return (
    <nav className="set-side" aria-label={t("settings.title")}>
      {children}
      <Segmented
        label={t("settings.by.label")}
        className="set-by"
        value={by}
        onChange={onBy}
        options={[
          { value: "areas", label: t("settings.by.areas") },
          { value: "goals", label: t("settings.by.goals") },
        ]}
      />
      {by === "goals" && <p id="set-lead" className="set-lead">{t("settings.goals.lead")}</p>}
      <ul className="set-nav" aria-labelledby={by === "goals" ? "set-lead" : undefined} onKeyDown={(e) => void rovingKeys(e, "button", "vertical")}>
        {by === "goals"
          ? GOALS.map((g) => (
              <li key={g.id}>
                <button type="button" className="set-nav-item" tabIndex={tab(`goal/${g.id}`)} aria-current={!searching && at === `goal/${g.id}` ? "location" : undefined} onClick={() => pick(`goal/${g.id}`)}>
                  <Icon name={g.icon} size={16} />
                  {t(g.title)}
                </button>
              </li>
            ))
          : AREAS.map((a) => {
              const here = !searching && area === a.id;
              return (
                <li key={a.id}>
                  <button type="button" className="set-nav-item" tabIndex={tab(`${a.id}/0`)} aria-current={here ? "true" : undefined} onClick={() => pick(`${a.id}/0`)}>
                    <Icon name={a.icon} size={16} />
                    {t(a.label)}
                  </button>
                  {a.groups.length > 1 && (
                    <Collapse open={here}>
                      <ul className="set-nav-subs">
                        {a.groups.map((g, i) => {
                          if (!g.panel && g.ids.length > 0 && g.ids.every((id) => !shown(entry(id), ctx))) return null;
                          return (
                            <li key={i}>
                              <button type="button" className="set-nav-sub" tabIndex={i ? tab(`${a.id}/${i}`) : -1} aria-current={at === `${a.id}/${i}` ? "location" : undefined} onClick={() => pick(`${a.id}/${i}`)}>
                                {g.label &&
                                  t(
                                    g.label === "performance.os.title"
                                      ? ctx.caps.os === "macos"
                                        ? "performance.os.titleMac"
                                        : ctx.caps.os === "linux"
                                          ? "performance.os.titleLinux"
                                          : g.label
                                      : g.label,
                                  )}
                              </button>
                            </li>
                          );
                        })}
                      </ul>
                    </Collapse>
                  )}
                </li>
              );
            })}
      </ul>
    </nav>
  );
}

const Page = memo(function Page({ by }: { by: By }) {
  let n = 0;
  const later = (p: Part) => {
    const i = n++;
    return (
      <Later key={i} n={i} by={by} block={p.block}>
        {p.draw()}
      </Later>
    );
  };
  if (by === "goals")
    return GOALS.map((g, c) => (
      <section key={g.id} className="set-area" aria-labelledby={`set-goal-${g.id}`}>
        <header className="set-goal-head" data-block={`goal/${g.id}`}>
          <h2 id={`set-goal-${g.id}`} className="page-title">{t(g.title)}</h2>
          <p className="page-sub">{t(g.say)}</p>
        </header>
        {PARTS.goals[c].map(later)}
      </section>
    ));
  return AREAS.map((a, c) => (
    <section key={a.id} className="set-area" aria-labelledby={`set-area-${a.id}`}>
      <h2 id={`set-area-${a.id}`} className="page-title set-area-title" data-block={`${a.id}/0`}>{t(a.label)}</h2>
      {PARTS.areas[c].map(later)}
    </section>
  ));
});

function Results({ q, groups }: { q: string; groups: HitGroup[] }) {
  const moreIds = groups.flatMap((g) => g.hits.filter((h) => h.where === "more").map((h) => h.via.id)).join(" ");
  const more = useMemo(() => new Set(moreIds.split(" ")), [moreIds]);
  if (!groups.length) return <p className="empty enter">{t("settings.searchNone", { q: q.trim() })}</p>;
  return (
    <SearchHits value={more}>
      <ListPresence items={groups} getKey={(g) => keyOf(g.place)} className="set-results" render={(g) => <ResultGroup group={g} />} />
    </SearchHits>
  );
}

const hitIds = (g: HitGroup) => g.hits.map((h) => h.row.id).join(" ");

const ResultGroup = memo(function ResultGroup({ group }: { group: HitGroup }) {
  return (
    <section className="set-section">
      <h2 className="section-title set-heading">{placeNames(group.place).join(" · ")}</h2>
      <ListPresence
        items={group.hits}
        getKey={(h) => h.row.id}
        className="panel set-group"
        itemClassName="set-wrap"
        render={(h) => (isRow(h.row) ? <EntryRow id={h.row.id} /> : <LinkRow row={h.row} />)}
      />
    </section>
  );
}, (a, b) => keyOf(a.group.place) === keyOf(b.group.place) && hitIds(a.group) === hitIds(b.group));

function GoalLinks({ start, links }: { start: boolean; links: readonly string[] }) {
  const ctx = useScopeCtx();
  const visible = links.filter((id) => shown(entry(id), ctx));
  if (!visible.length) return null;
  return (
    <SettingSection sub label={start ? "settings.goals.elsewhere" : "settings.goals.where"}>
      {visible.map((id) => (
        <div key={id} className="set-wrap">
          <LinkRow row={entry(id)} />
        </div>
      ))}
    </SettingSection>
  );
}

function LinkRow({ row }: { row: Entry }) {
  const ctx = useScopeCtx();
  const place = row.place;
  const area = place.view === "settings" ? AREAS.find((a) => a.id === place.area) : undefined;
  return (
    <button type="button" className="set-row set-link" onClick={() => jumpTo(row.id)}>
      <span className="set-link-icon">
        <Icon name={area?.icon ?? VIEW_ICON[place.view] ?? "settings"} size={15} />
      </span>
      <span className="set-text">
        <span className="set-label block">{t(row.label)}</span>
        {row.hint && <span className="set-hint block">{dyn(row.hint, ctx)}</span>}
      </span>
      <span className="set-go">
        {t(area?.label ?? VIEW_NAME[place.view])}
        <Icon name="chevron" size={14} className="-rotate-90 rtl:rotate-90" />
      </span>
    </button>
  );
}
