import { useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from "react";
import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { AnimatePresence, motion } from "motion/react";
import "./accounts.css";
import { api, type AccountStatus, type AccountSummary, type Density, type Group, type Presence, type VaultMode } from "../../api";
import { accountValueQuery, qk, setAccounts, useInstances, usePresence, useSettings, useUpdateAccount } from "../../data";
import { isRtl, t, type Key } from "../../i18n";
import { announce, overlayOpen } from "../../ui/a11y";
import { Kbd } from "../../ui/Bits";
import { Button, IconButton } from "../../ui/Button";
import { ConfirmDialog } from "../../ui/Dialog";
import { Input } from "../../ui/Field";
import { Icon } from "../../ui/Icon";
import { SPRING, Swap, TWEEN, useReducedMotionFlag } from "../../ui/motion";
import { MenuCheckItem, MenuRadioItem, Popover, useAnchor } from "../../ui/Popover";
import { Divider, usePanelWidth } from "../../ui/Resizer";
import { toast, toastError } from "../../ui/Toast";
import { isLive } from "../launch/Running";
import { PasswordDialog } from "../vault/PasswordDialog";
import { AccountMenu, type MenuAt } from "./AccountMenu";
import { AccountsTable } from "./AccountsTable";
import { AccountsToolbar, Counted } from "./AccountsToolbar";
import { BulkEditDialog } from "./BulkEditDialog";
import { colLabel, COLS, colText, nextSort, sorted, useCols, useSort, type Col, type Extra } from "./columns";
import { DetailPanel, type DetailTab } from "./DetailPanel";
import { ExportCookies } from "./ExportCookies";
import { GroupChips } from "./GroupsNav";
import { accountName, ago, checkedToast, useRemoveAccounts } from "./shared";
import { canSignInAgain, signInAgain } from "./SignInAgainDialog";

type Filter = "all" | "inGame" | "online" | "offline" | Exclude<AccountStatus, "valid"> | "standing" | "fav" | "own";
const FILTERS: { key: Filter; label: Key }[] = [
  { key: "all", label: "accounts.filter.all" },
  { key: "inGame", label: "accounts.presence.inGame" },
  { key: "online", label: "accounts.presence.online" },
  { key: "offline", label: "accounts.presence.offline" },
  { key: "invalid", label: "accounts.status.invalid" },
  { key: "challenged", label: "accounts.status.challenged" },
  { key: "unknown", label: "accounts.status.unknown" },
  { key: "standing", label: "accounts.filter.standing" },
  { key: "fav", label: "accounts.filter.fav" },
  { key: "own", label: "accounts.detail.overrides" },
];

const hasOwn = (a: AccountSummary) =>
  a.fpsCap !== null || a.launchArgs !== null || a.fullQuality || a.discordMuted || a.allowDisconnect || a.rejoinSameServer || Object.keys(a.customFlags).length > 0;

const shownKey = (a: AccountSummary, p?: Presence): Filter | "valid" => {
  if (a.status !== "valid") return a.status;
  if (!p || p.kind === "unknown") return "valid";
  return p.kind === "studio" ? "online" : p.kind;
};
const inFilter = (a: AccountSummary, f: Filter, p?: Presence) =>
  f === "all" || (f === "fav" ? a.favourite : f === "own" ? hasOwn(a) : f === "standing" ? a.standing === "banned" || a.standing === "warned" : shownKey(a, p) === f);
const isTyping = (el: EventTarget | null) =>
  el instanceof HTMLElement && (el.matches("textarea, select, input:not([type=checkbox]):not([type=radio])") || el.isContentEditable);
const SHEET = 760;
let validatedThisSession = false;

export function AccountsView({ accounts, groups, density, vaultMode, clipboardSeconds, group, setGroup, selected, setSelected, onAdd, onLaunch }: {
  accounts: AccountSummary[];
  groups: Group[];
  density: Density;
  vaultMode: VaultMode;
  clipboardSeconds: number;
  group: number | null;
  setGroup: (id: number | null) => void;
  selected: number | null;
  setSelected: (id: number | null) => void;
  onAdd: () => void;
  onLaunch: (ids: number[]) => void;
}) {
  const detail = usePanelWidth("detail", 340, 280, 560);
  const qc = useQueryClient();
  const update = useUpdateAccount();
  const reduced = useReducedMotionFlag();
  const main = useRef<HTMLElement>(null);
  const sheetRef = useRef<HTMLElement>(null);
  const filterInput = useRef<HTMLInputElement>(null);
  const statusMenu = useAnchor();
  const colsMenu = useAnchor();
  const [cols, setCols] = useCols();
  const [sort, setSort] = useSort();
  const [q, setQ] = useState("");
  const [filter, setFilter] = useState<Filter>("all");
  const [checked, setChecked] = useState<Set<number>>(() => new Set());
  const [mainSkipped, setMainSkipped] = useState(false);
  const rangeFrom = useRef<number | null>(null);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const [tab, setTab] = useState<DetailTab>("overview");
  const [narrow, setNarrow] = useState(false);
  const [sheet, setSheet] = useState(false);
  const [befriendOpen, setBefriendOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [exportIds, setExportIds] = useState<number[] | null | undefined>(undefined);
  const [signOutIds, setSignOutIds] = useState<number[] | null>(null);
  const [order, setOrder] = useState<number[] | null>(null);
  const [now, tick] = useReducer(() => Date.now(), Date.now());
  const compact = density === "compact";
  const instances = useInstances().data;
  const live = useMemo(() => new Map((instances ?? []).filter(isLive).map((i) => [i.accountId, i])), [instances]);
  if (!narrow && sheet) setSheet(false);

  useEffect(() => {
    const timer = setInterval(tick, 60_000);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => setOrder(null), [accounts]);
  useLayoutEffect(() => {
    const el = main.current;
    if (!el) return;
    setNarrow(el.offsetWidth < SHEET);
    const ro = new ResizeObserver(() => setNarrow(el.offsetWidth < SHEET));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const byId = useMemo(() => new Map(accounts.map((a) => [a.id, a])), [accounts]);
  const groupById = useMemo(() => new Map(groups.map((g) => [g.id, g])), [groups]);
  const ordered = useMemo(() => (order ? order.flatMap((id) => byId.get(id) ?? []) : accounts), [order, byId, accounts]);
  const inGroup = useMemo(() => (group === null || !groupById.has(group) ? ordered : ordered.filter((a) => a.groupIds.includes(group))), [group, groupById, ordered]);
  const needle = q.trim().toLowerCase();
  const matching = useMemo(
    () => (needle ? inGroup.filter((a) => `${a.alias}\n${a.displayName}\n@${a.username}\n${a.userId}\n${a.notes}`.toLowerCase().includes(needle)) : inGroup),
    [inGroup, needle],
  );
  const presenceIds = useMemo(
    () => {
      const ids = inGroup.filter((a) => a.status === "valid").map((a) => a.id).sort((x, y) => x - y);
      return filter === "all" ? ids.slice(0, 100) : ids;
    },
    [inGroup, filter],
  );
  const presence = usePresence(presenceIds).data;
  const has = useCallback((c: Col) => cols.includes(c), [cols]);
  const playtime = useQuery({ queryKey: ["playtime"], queryFn: api.playtimeList, enabled: has("playtime"), staleTime: 60_000 }).data;
  const robux = useQuery({ queryKey: ["accountsRobux"], queryFn: api.accountsRobux, enabled: has("robux"), staleTime: 60_000 }).data;
  const values = useQueries({ queries: has("rap") ? accounts.map((a) => accountValueQuery(a.id)) : [] });
  const rapKey = values.map((v) => v.dataUpdatedAt).join(",");
  const extra: Extra = useMemo(() => {
    const pt = new Map<number, number>();
    for (const r of playtime ?? []) pt.set(r.accountId, (pt.get(r.accountId) ?? 0) + r.ms);
    return {
      playtime: pt,
      robux: new Map(robux ?? []),
      rap: new Map(values.flatMap((v, i) => (v.data ? [[accounts[i]!.id, v.data.rap] as const] : []))),
    };
  }, [playtime, robux, rapKey, accounts]);
  const sortNow = useMemo(() => (sort.by === "order" || sort.by === "name" || has(sort.by) ? sort : { by: "order" as const, desc: false }), [sort, has]);
  const shown = useMemo(() => sorted(matching.filter((a) => inFilter(a, filter, presence?.get(a.id))), sortNow, extra, accountName), [matching, filter, presence, sortNow, extra]);
  const filterCounts = useMemo(() => {
    const out: Record<Filter, number> = {
      all: matching.length,
      inGame: 0,
      online: 0,
      offline: 0,
      invalid: 0,
      challenged: 0,
      unknown: 0,
      standing: 0,
      fav: 0,
      own: 0,
    };
    for (const a of matching) {
      if (a.favourite) out.fav++;
      if (hasOwn(a)) out.own++;
      if (a.standing === "banned" || a.standing === "warned") out.standing++;
      const k = shownKey(a, presence?.get(a.id));
      if (k !== "valid") out[k]++;
    }
    return out;
  }, [matching, presence]);
  const checkedIds = useMemo(() => accounts.filter((a) => checked.has(a.id)).map((a) => a.id), [accounts, checked]);
  const canPlay = (id: number) => byId.get(id)?.status === "valid" && !live.has(id);
  const current = (selected !== null && byId.get(selected)) || shown[0] || null;
  const openId = narrow && !sheet ? undefined : current?.id;
  const needsSignIn = useMemo(() => accounts.filter((a) => a.status === "invalid").length, [accounts]);
  const again = useMemo(() => accounts.filter(canSignInAgain).map((a) => a.id), [accounts]);
  const lastChecked = useMemo(() => Math.max(0, ...accounts.map((a) => a.statusCheckedAt ?? 0)) || null, [accounts]);
  const activeGroup = group === null ? null : groupById.get(group) ?? null;
  const emptyText = activeGroup && accounts.length && !inGroup.length ?t("accounts.groupEmpty", { name: activeGroup.name }) : t("accounts.noMatch");
  const friendable = useMemo(() => checkedIds.filter((id) => byId.get(id)?.status === "valid").length, [checkedIds, byId]);
  const mainAccount = useMemo(() => accounts.find((a) => a.main), [accounts]);
  const mainToBefriend = useMemo(() => checkedIds.map((id) => byId.get(id)).find((a) => a?.main && a.status === "valid"), [checkedIds, byId]);
  if (mainSkipped && (checked.size === 0 || (mainAccount && checked.has(mainAccount.id)))) setMainSkipped(false);

  const validate = useMutation({
    mutationFn: async (ids?: number[]) => ({ started: Date.now(), list: await api.accountsValidate(ids) }),
    onSuccess: ({ started, list }, ids) => {
      qc.setQueryData(qk.accounts, list);
      toast(checkedToast(list, started, ids));
    },
  });
  useEffect(() => {
    if (validatedThisSession || !accounts.length) return;
    validatedThisSession = true;
    const fresh = accounts.every((a) => a.statusCheckedAt !== null && Date.now() - a.statusCheckedAt < 10 * 60_000);
    if (!fresh) validate.mutate(undefined);
  }, []);
  const checking = validate.isPending ? (validate.variables ?? null) : undefined;
  const isChecking = (id: number) => checking === null || (checking !== undefined && checking.includes(id));
  const runValidate = (ids?: number[]) => {
    if (!validate.isPending && accounts.length) validate.mutate(ids);
  };

  const befriend = useMutation({
    mutationFn: (ids: number[]) => api.accountsBefriend(ids),
    onSuccess: (r) => {
      const names = r.challenged.map((id) => byId.get(id)?.username).filter(Boolean).join(", ");
      toast(
        [
          t("accounts.toast.befriended", { count: r.added }),
          r.already && t("accounts.toast.alreadyFriends", { count: r.already }),
          r.failed && t("accounts.toast.befriendFailed", { count: r.failed }),
          names && t("accounts.toast.befriendCaptcha", { names }),
        ]
          .filter(Boolean)
          .join(" · "),
        r.failed ? "error" : "ok",
        r.challenged.length > 0,
      );
    },
  });

  const signOut = useMutation({
    mutationFn: ({ ids, password }: { ids: number[]; password?: string }) => api.accountsSignOutOthers(ids, password),
    meta: { quiet: true },
    onSuccess: (r) =>
      toast(
        [
          t("accounts.signOut.done", { n: r.done }),
          r.skipped.length > 0 && t("accounts.signOut.skipped", { names: r.skipped.join(", ") }),
          r.failed.length > 0 && t("accounts.signOut.failed", { names: r.failed.join("; ") }),
        ]
          .filter(Boolean)
          .join(" · "),
        r.failed.length ? "error" : "ok",
        r.failed.length > 0,
      ),
    onSettled: () => qc.invalidateQueries({ queryKey: qk.accounts }),
  });

  const removing = useRemoveAccounts(accounts, (ids) => {
    const keep = (a: AccountSummary) => !ids.includes(a.id);
    const last = shown.length - 1 - [...shown].reverse().findIndex((a) => !keep(a));
    const next = shown.slice(last + 1).find(keep) ?? shown.slice(0, last).reverse().find(keep);
    refocus.current = next?.id ?? null;
    setChecked(new Set());
  });

  const reorder = useMutation({
    mutationFn: (ids: number[]) => api.accountsReorder(ids),
    onError: () => qc.invalidateQueries({ queryKey: qk.accounts }),
  });
  const applyOrder = (ids: number[]) => {
    setOrder(ids);
    setAccounts(qc, (list) => list.map((a) => ({ ...a, sortOrder: ids.indexOf(a.id) })));
    reorder.mutate(ids);
  };

  const refocus = useRef<number | null | undefined>(undefined);
  useEffect(() => {
    if (refocus.current === undefined || removing.open) return;
    const id = refocus.current;
    refocus.current = undefined;
    const to = (id !== null && document.querySelector<HTMLElement>(`[data-name="${id}"]`)) || document.getElementById("account-filter") || document.querySelector<HTMLElement>("[data-rest]");
    to?.focus();
  }, [removing.open, accounts]);

  const protectMain = useSettings().data?.protectMain ?? true;
  const pickable = protectMain ? shown.filter((a) => !a.main) : shown;
  const shownChecked = pickable.filter((a) => checked.has(a.id)).length;
  const allShown = pickable.length > 0 && shownChecked === pickable.length;
  const skipsMain = pickable.length < shown.length;
  const setTicks = (next: Set<number>) => {
    setChecked(next);
    announce(t("accounts.selected", { count: accounts.filter((a) => next.has(a.id)).length }));
  };
  const selectAll = () => {
    setTicks(new Set([...checked, ...pickable.map((a) => a.id)]));
    if (skipsMain) setMainSkipped(true);
  };
  const toggleAll = () => {
    if (!allShown) return selectAll();
    const n = new Set(checked);
    for (const a of shown) n.delete(a.id);
    setTicks(n);
  };
  const tickRow = (id: number, range: boolean) => {
    const on = !checked.has(id);
    const [a, b] = [shown.findIndex((x) => x.id === rangeFrom.current), shown.findIndex((x) => x.id === id)];
    let ids = [id];
    if (range && a >= 0 && b >= 0) {
      const span = shown.slice(Math.min(a, b), Math.max(a, b) + 1);
      ids = span.filter((x) => x.id === id || !(protectMain && x.main)).map((x) => x.id);
      if (on && ids.length < span.length) setMainSkipped(true);
    }
    rangeFrom.current = id;
    setChecked((s) => {
      const n = new Set(s);
      for (const x of ids) if (on) n.add(x);
      else n.delete(x);
      return n;
    });
  };
  const clear = () => checked.size > 0 && setTicks(new Set());
  const shownCount = shown.length;
  const filterKey = `${q}\n${filter}\n${group}`;
  const lastFilter = useRef(filterKey);
  useEffect(() => {
    if (lastFilter.current === filterKey) return;
    lastFilter.current = filterKey;
    const timer = setTimeout(() => announce(shownCount ? t("accounts.shown", { count: shownCount }) : emptyText), 600);
    return () => clearTimeout(timer);
  }, [filterKey]);

  const open = (id: number) => {
    setSelected(id);
    if (narrow) setSheet(true);
  };
  const closeSheet = () => {
    const id = current?.id;
    setSheet(false);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-name="${id}"]`)?.focus({ preventScroll: true }));
  };
  useEffect(() => {
    if (sheet) sheetRef.current?.focus({ preventScroll: true });
  }, [sheet]);

  const keyRef = useRef({ selectAll, runValidate, checkedIds, openId, askRemove: removing.ask, sheet, closeSheet, clear });
  keyRef.current = { selectAll, runValidate, checkedIds, openId, askRemove: removing.ask, sheet, closeSheet, clear };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || overlayOpen()) return;
      const typing = isTyping(e.target);
      const ctrl = e.ctrlKey || e.metaKey;
      const k = e.key.toLowerCase();
      const cur = keyRef.current;
      if (ctrl && k === "a" && !typing) {
        e.preventDefault();
        cur.selectAll();
      } else if (ctrl && k === "r") {
        e.preventDefault();
        cur.runValidate(cur.checkedIds.length ? cur.checkedIds : undefined);
      } else if (e.key === "Delete" && !typing) {
        const row = e.target instanceof Element ? e.target.closest<HTMLElement>("tr[data-id]") : null;
        const ids = cur.checkedIds.length ? cur.checkedIds : row ? [Number(row.dataset.id)] : cur.openId !== undefined ? [cur.openId] : [];
        if (ids.length) cur.askRemove(ids);
      } else if (e.key === "Escape" && !typing) {
        if (cur.sheet) cur.closeSheet();
        else cur.clear();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  async function addToGroup(g: Group) {
    const targets = checkedIds.flatMap((id) => byId.get(id) ?? []).filter((a) => !a.groupIds.includes(g.id));
    try {
      for (const a of targets) await update.mutateAsync({ id: a.id, patch: { groupIds: [...a.groupIds, g.id] } });
      toast(t("accounts.toast.addedToGroup", { count: checkedIds.length, group: g.name }));
    } catch {
    }
  }

  const counts = (f: Filter) => filterCounts[f];
  const cellsOf = useCallback((a: AccountSummary) => cols.map((c) => colText(c, a, extra, now)).join("\t"), [cols, extra, now]);
  const clearFilters = () => {
    setQ("");
    setFilter("all");
    setGroup(null);
  };

  const panel = current && (
    <AnimatePresence mode="popLayout">
      <motion.div
        key={current.id}
        className="flex-1 min-h-0 flex flex-col"
        initial={{ opacity: 0 }}
        animate={{ opacity: 1, transition: TWEEN.fade }}
        exit={{ opacity: 0, transition: TWEEN.exit }}
      >
        <DetailPanel
          account={current}
          groups={groups}
          vaultMode={vaultMode}
          clipboardSeconds={clipboardSeconds}
          checking={isChecking(current.id)}
          instance={live.get(current.id)}
          tab={tab}
          onTab={setTab}
          onValidate={() => runValidate([current.id])}
          onRemove={() => removing.ask([current.id])}
          onLaunch={() => onLaunch([current.id])}
          menuOpen={menu?.solo === true && menu.id === current.id}
          onMenu={(from) => {
            const r = from.getBoundingClientRect();
            setMenu({ id: current.id, x: r.left, y: r.bottom + 4, from, solo: true });
          }}
          onClose={narrow ? closeSheet : undefined}
        />
      </motion.div>
    </AnimatePresence>
  );
  const pin = () => current && setSelected(current.id);
  const away = (isRtl() ? -1 : 1) * (reduced ? 0 : 32);

  return (
    <>
      <main ref={main} className={`@container scroll flex-1 min-w-0 page pb-6 flex flex-col gap-4 ${compact ? "compact" : ""}`}>
        <header className="flex flex-wrap items-start gap-x-6 gap-y-3">
          <div className="min-w-0 pt-1">
            <h1 className="page-title">{t("accounts.title")}</h1>
            <p className="page-sub flex flex-wrap items-center gap-x-3 gap-y-1">
              <span>
                <Counted k="accounts.total" n={accounts.length} />
              </span>
              {needsSignIn > 0 && (
                <button
                  type="button"
                  className="status-pill acc-need"
                  aria-pressed={filter === "invalid"}
                  onClick={() => {
                    if (filter === "invalid") return setFilter("all");
                    clearFilters();
                    setFilter("invalid");
                  }}
                >
                  <span aria-hidden="true" className="status-mark" data-shape="diamond" />
                  <span className="text-fg">
                    <Counted k="accounts.toast.needSignIn" n={needsSignIn} />
                  </span>
                </button>
              )}
              {again.length > 0 && (
                <Button size="sm" icon="signin" onClick={() => signInAgain(again)}>{t("accounts.again.all", { count: again.length })}</Button>
              )}
            </p>
          </div>
          <AccountsToolbar
            total={accounts.length}
            selected={checkedIds}
            groups={groups}
            playable={checkedIds.filter(canPlay).length}
            friendable={friendable}
            mainSkipped={mainSkipped}
            checking={checking !== undefined}
            befriending={befriend.isPending}
            onCheckAll={() => runValidate()}
            onCheck={() => runValidate(checkedIds)}
            onExport={setExportIds}
            onAdd={onAdd}
            onPlay={() => onLaunch(checkedIds)}
            onBefriend={() => setBefriendOpen(true)}
            onAddToGroup={addToGroup}
            onEdit={() => setEditing(true)}
            onRemove={() => removing.ask(checkedIds)}
            onClear={clear}
          />
        </header>

        {accounts.length === 0 ? (
          <>
            {groups.length > 0 && (
              <div className="flex flex-wrap items-center gap-2">
                <GroupChips groups={groups} accounts={accounts} active={activeGroup?.id ?? null} onPick={setGroup} />
              </div>
            )}
            <Empty onAdd={onAdd} />
          </>
        ) : (
          <div className="relative flex-1 min-h-0 flex flex-col gap-4">
            <div className="flex flex-wrap items-center gap-2" inert={(narrow && sheet) || undefined}>
              <div className="acc-search relative flex-[1_1_220px] min-w-[200px] max-w-[320px] flex">
                <Input
                  ref={filterInput}
                  id="account-filter"
                  data-find
                  leading="search"
                  aria-label={t("accounts.filterLabel")}
                  placeholder={t("accounts.filterPlaceholder")}
                  value={q}
                  onChange={(e) => setQ(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Escape" && q) {
                      e.stopPropagation();
                      setQ("");
                    }
                  }}
                />
                <span className="absolute inset-y-0 end-1.5 grid place-items-center">
                  <Swap k={q ? "clear" : "keys"} variant="blur">
                    {q ? (
                      <IconButton
                        icon="x"
                        size="sm"
                        label={t("accounts.clearSearch")}
                        onClick={() => {
                          setQ("");
                          filterInput.current?.focus();
                        }}
                      />
                    ) : (
                      <span aria-hidden="true" className="acc-keys pe-1">
                        <Kbd keys="Ctrl+F" />
                      </span>
                    )}
                  </Swap>
                </span>
              </div>
              <button type="button" className="chip" popoverTarget="status-filter" style={statusMenu.style} data-on={filter !== "all" || undefined} aria-haspopup="menu">
                <Icon name="sliders" size={14} />
                {filter === "all" ? t("accounts.filter.status") : t(FILTERS.find((f) => f.key === filter)!.label)}
                <Icon name="chevron" size={12} />
              </button>
              <Popover id="status-filter" anchor={statusMenu.name} role="menu" label={t("accounts.filter.status")}>
                {FILTERS.map((f) => (
                  <MenuRadioItem
                    key={f.key}
                    checked={filter === f.key}
                    onSelect={() => {
                      setFilter(f.key);
                      document.getElementById("status-filter")?.hidePopover();
                    }}
                  >
                    <span className="flex items-baseline justify-between gap-4">
                      <span className="truncate">{t(f.label)}</span>
                      <span className="text-[12px] text-fg-3 tabular-nums">{counts(f.key)}</span>
                    </span>
                  </MenuRadioItem>
                ))}
              </Popover>
              <button type="button" className="chip" popoverTarget="account-cols" style={colsMenu.style} data-on={cols.length > 0 || undefined} aria-haspopup="menu">
                <Icon name="grid" size={14} />
                {t("accounts.columns")}
                <Icon name="chevron" size={12} />
              </button>
              <Popover id="account-cols" anchor={colsMenu.name} role="menu" label={t("accounts.columns")}>
                {COLS.map((c) => (
                  <MenuCheckItem key={c.id} checked={has(c.id)} onChange={(on) => setCols(on ? COLS.map((x) => x.id).filter((id) => id === c.id || has(id)) : cols.filter((id) => id !== c.id))}>
                    {colLabel(c.id)}
                  </MenuCheckItem>
                ))}
              </Popover>
              {sortNow.by !== "order" && (
                <button type="button" className="chip" onClick={() => setSort({ by: "order", desc: false })}>
                  <Icon name="x" size={12} />
                  {t("accounts.myOrder")}
                </button>
              )}
              <GroupChips groups={groups} accounts={accounts} active={activeGroup?.id ?? null} onPick={setGroup} />
            </div>

            <div className="flex-[1_1_240px] min-h-0 flex" inert={(narrow && sheet) || undefined}>
              <div className="panel flex-1 min-w-0 flex flex-col overflow-hidden">
                <AccountsTable
                  rows={shown}
                  ordered={ordered}
                  groupById={groupById}
                  presence={presence}
                  compact={compact}
                  now={now}
                  currentId={openId}
                  checked={checked}
                  all={allShown}
                  some={shownChecked > 0}
                  live={live}
                  isChecking={isChecking}
                  onTick={tickRow}
                  onTickAll={toggleAll}
                  onOpen={open}
                  onMenu={(id, x, y, from) => {
                    setSelected(id);
                    setMenu({ id, x, y, from });
                  }}
                  onLaunch={(id) => onLaunch([id])}
                  menuId={menu && !menu.solo ? menu.id : undefined}
                  onReorder={applyOrder}
                  emptyText={emptyText}
                  onClearFilters={clearFilters}
                  cols={cols}
                  cellsOf={cellsOf}
                  sort={sortNow}
                  onSort={(by) => setSort(nextSort(sortNow, by))}
                />
                <footer className="h-9 flex-none flex items-center gap-4 px-4 meta border-t border-line">
                  <span>{lastChecked ? t("accounts.footerChecked", { when: ago(lastChecked, now) }) : t("accounts.footerNotChecked")}</span>
                  <span className="mono ms-auto">v{import.meta.env.APP_VERSION}</span>
                </footer>
              </div>
              {!narrow && current && (
                <>
                  <Divider panel={detail} side="right" label={t("accounts.detailsWidth")} />
                  <aside
                    aria-label={t("accounts.details")}
                    onFocusCapture={pin}
                    style={{ width: detail.width, maxWidth: "40cqw" }}
                    className="panel relative flex-none ms-3 overflow-hidden flex flex-col"
                  >
                    {panel}
                  </aside>
                </>
              )}
            </div>
            <AnimatePresence>
              {narrow && sheet && current && (
                <motion.aside
                  key="sheet"
                  ref={sheetRef}
                  tabIndex={-1}
                  aria-label={t("accounts.details")}
                  onFocusCapture={pin}
                  className="acc-sheet"
                  initial={{ opacity: 0, x: away }}
                  animate={{ opacity: 1, x: 0, transition: SPRING.gentle }}
                  exit={{ opacity: 0, x: away / 2, transition: TWEEN.exit }}
                >
                  {panel}
                </motion.aside>
              )}
            </AnimatePresence>
          </div>
        )}
      </main>

      <AccountMenu
        at={menu}
        account={menu ? byId.get(menu.id) : undefined}
        selection={checkedIds}
        byId={byId}
        live={live}
        canLaunch={canPlay}
        onClose={() => setMenu(null)}
        onLaunch={onLaunch}
        onValidate={runValidate}
        onSignOut={(ids) => {
          if (!signOut.isPending) setSignOutIds(ids);
        }}
        onRemove={removing.ask}
      />
      {removing.dialogs}
      <BulkEditDialog accounts={editing ? checkedIds.flatMap((id) => byId.get(id) ?? []) : null} groups={groups} onClose={() => setEditing(false)} />
      <ConfirmDialog
        open={befriendOpen}
        onClose={() => setBefriendOpen(false)}
        onConfirm={() => {
          setBefriendOpen(false);
          befriend.mutate(checkedIds);
        }}
        busy={befriend.isPending}
        title={t("accounts.befriendTitle")}
        text={
          <>
            {t("accounts.befriendText", { count: friendable, pairs: (friendable * (friendable - 1)) / 2 })}
            {mainToBefriend && <p className="alert mt-2">{t("accounts.removeMainWarning", { name: `@${mainToBefriend.username}` })}</p>}
          </>
        }
        confirmLabel={t("accounts.befriend")}
      />
      {vaultMode === "master" ? (
        <PasswordDialog
          open={signOutIds !== null}
          onClose={() => setSignOutIds(null)}
          title={t("accounts.signOut.title")}
          text={t("accounts.signOut.text")}
          submitLabel={t("accounts.signOut.confirm")}
          current
          onSubmit={({ current }) => signOut.mutateAsync({ ids: signOutIds ?? [], password: current })}
        />
      ) : (
        <ConfirmDialog
          open={signOutIds !== null}
          onClose={() => setSignOutIds(null)}
          onConfirm={() => {
            setSignOutIds(null);
            if (signOutIds) signOut.mutate({ ids: signOutIds }, { onError: toastError });
          }}
          busy={signOut.isPending}
          title={t("accounts.signOut.title")}
          text={t("accounts.signOut.text")}
          confirmLabel={t("accounts.signOut.confirm")}
        />
      )}
      <ExportCookies ids={exportIds} accounts={accounts} vaultMode={vaultMode} onClose={() => setExportIds(undefined)} />
    </>
  );
}

function Empty({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="enter flex-1 grid place-items-center p-8">
      <div className="empty max-w-sm">
        <span className="num w-12 h-12 text-fg-2">
          <Icon name="accounts" size={20} />
        </span>
        <h2 className="section-title text-fg">{t("accounts.emptyTitle")}</h2>
        <p className="text-pretty">{t("accounts.emptyText")}</p>
        <Button icon="plus" onClick={onAdd}>
          {t("accounts.add.title")}
        </Button>
      </div>
    </div>
  );
}
