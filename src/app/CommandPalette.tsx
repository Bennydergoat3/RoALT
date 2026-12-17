import { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { api, type AccountSummary, type Favourite, type GameInfo } from "../api";
import { qk, useFavourites, useInstances } from "../data";
import { t, type Key } from "../i18n";
import { checkedToast } from "../features/accounts/shared";
import { clientName } from "../features/dashboard/ClientCard";
import { useWindowTools } from "../features/dashboard/windowTools";
import { recentPlaces } from "../features/launch/RecentGames";
import { isRunning } from "../features/launch/Running";
import { useCtx } from "../features/settings/kit/SettingRow";
import { jumpTo } from "../features/settings/jumpTo";
import { search } from "../features/settings/search";
import { useModal } from "../ui/Dialog";
import { Input } from "../ui/Field";
import { useListbox } from "../ui/listbox";
import { toast, toastError } from "../ui/Toast";
import { playTarget, VIEW_NAME, type View } from "./navigation";
import { rank, type Item } from "./palette";

const RECENT = 10;

const KIND: Record<string, Key | undefined> = {
  view: "palette.kind.view",
  setting: "palette.kind.setting",
  favourite: "palette.kind.favourite",
  recent: "palette.kind.recent",
  client: "palette.kind.client",
};

const checkAll = (qc: QueryClient) => {
  const started = Date.now();
  api.accountsValidate().then((list) => {
    qc.setQueryData(qk.accounts, list);
    toast(checkedToast(list, started));
  }, toastError);
};

export default function CommandPalette({ accounts, onClose, onView, onPickFavourite, onAdd, onLock }: {
  accounts: AccountSummary[];
  onClose: () => void;
  onView: (v: View) => void;
  onPickFavourite: (f: Favourite) => void;
  onAdd: () => void;
  onLock?: () => void;
}) {
  const qc = useQueryClient();
  const ctx = useCtx();
  const tools = useWindowTools();
  const favourites = useFavourites().data ?? [];
  const running = (useInstances().data ?? []).filter(isRunning);
  const playtime = useQuery({ queryKey: ["playtime"], queryFn: api.playtimeList, staleTime: 60_000 }).data ?? [];
  const [q, setQ] = useState("");
  const [back] = useState(() => document.activeElement);
  useEffect(() => () => void (back instanceof HTMLElement && back.focus({ preventScroll: true })), [back]);
  const modal = useModal(true, onClose, (d) => d.querySelector("input")?.focus());

  const accountById = useMemo(() => new Map(accounts.map((a) => [a.id, a])), [accounts]);
  const words = q.trim();
  const settings = useMemo(
    () => (words ? search(words, ctx).flatMap((g) => g.hits.map(({ row }): Item => ({ id: `setting:${row.id}`, kind: "setting", label: t(row.label), words, run: () => jumpTo(row.id) }))) : []),
    [words, ctx],
  );
  const places = useMemo(() => recentPlaces(playtime, RECENT), [playtime]);
  const items = useMemo(() => {
    const views = (Object.keys(VIEW_NAME) as View[]).filter((v) => v !== "mods" || ctx.caps.mods);
    return [
      ...views.map((v): Item => ({ id: `view:${v}`, kind: "view", label: t(VIEW_NAME[v]), run: () => onView(v) })),
      ...(running.length
        ? [
            { id: "act:tile", kind: "action", label: t("dashboard.tile"), run: () => void tools.tile(false) },
            { id: "act:minimize", kind: "action", label: t("dashboard.minimizeAll"), run: () => void tools.minimizeAll() },
            { id: "act:restore", kind: "action", label: t("dashboard.restoreAll"), run: () => void tools.restoreAll() },
          ]
        : []),
      { id: "act:add", kind: "action", label: t("accounts.add.title"), run: onAdd },
      { id: "act:check", kind: "action", label: t("accounts.validateAll"), run: () => checkAll(qc) },
      ...(onLock ? [{ id: "act:lock", kind: "action", label: t("ui.lockVault"), run: onLock }] : []),
      ...running.map((i): Item => ({
        id: `client:${i.id}`,
        kind: "client",
        label: t("palette.show", { name: clientName(i, accountById.get(i.accountId)) }),
        run: () => void api.instanceShow(i.id, "focus").catch(toastError),
      })),
      ...favourites.map((f): Item => ({ id: `fav:${f.id}`, kind: "favourite", label: f.name, run: () => onPickFavourite(f) })),
      ...places.map((p): Item => ({
        id: `recent:${p}`,
        kind: "recent",
        label: qc.getQueryData<GameInfo>(qk.game(p))?.name ?? t("dashboard.place", { id: p }),
        words: String(p),
        run: () => playTarget({ kind: "place", placeId: p, launchData: null }),
      })),
      ...settings,
    ];
  }, [ctx.caps.mods, running, tools, onView, onAdd, qc, onLock, accountById, favourites, onPickFavourite, places, settings]);
  const shown = useMemo(() => rank(items, q), [items, q]);

  const run = (i: number) => {
    onClose();
    shown[i].run();
  };
  const box = useListbox(shown.length, run);

  return (
    <dialog
      {...modal}
      className="dlg palette"
      aria-label={t("palette.title")}
      data-tauri-drag-region="false"
    >
      <Input
        leading="search"
        role="combobox"
        aria-expanded="true"
        aria-controls={box.listId}
        aria-autocomplete="list"
        aria-activedescendant={box.activeId}
        aria-label={t("palette.title")}
        placeholder={t("palette.placeholder")}
        autoComplete="off"
        value={q}
        onChange={(e) => {
          setQ(e.target.value);
          box.reset();
        }}
        onKeyDown={box.onKeyDown}
      />
      <ul id={box.listId} role="listbox" aria-label={t("palette.title")} className="scroll palette-list">
        {shown.map((item, i) => {
          const kind = KIND[item.kind];
          return (
            <li key={item.id} {...box.option(i)} className="menu-item">
              <span className="flex-1 min-w-0 truncate">{item.label}</span>
              {kind && <span className="text-xs text-fg-2">{t(kind)}</span>}
            </li>
          );
        })}
      </ul>
      {!shown.length && <p role="status" className="px-4 pb-4 text-[13px] text-fg-2">{t("palette.empty")}</p>}
    </dialog>
  );
}
