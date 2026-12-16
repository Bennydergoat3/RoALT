import { useEffect, useState } from "react";
import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api, type AccountSummary, type LaunchTarget } from "../../api";
import { qk, useBulk, useGame, useInstances, useMultiStatus } from "../../data";
import { t } from "../../i18n";
import { readStored, writeStored } from "../../ui/stored";
import { launchBlocked, launchOne, launchSame, useLaunchStep } from "../launch/launchQueue";
import { recentPlaces } from "../launch/RecentGames";
import { isLive, isRunning } from "../launch/Running";
import { firstMissing, friendPlace, joinFrom, joinTarget, launchable, searchable, type Game, type Join, type Step } from "./rules";

const TOGETHER_KEY = "roalt.simple.together";
const PUBLIC: Join = { kind: "public" };

export function usePlay(accounts: AccountSummary[], picked: number[], setPicked: (ids: number[]) => void, onStarted: () => void) {
  const [at, setAt] = useState<Step>(0);
  const [pickedGame, setPickedGame] = useState<Game | null>(null);
  const [placeId, setPlaceId] = useState<number | undefined>(undefined);
  const [join, setJoin] = useState<Join>(PUBLIC);
  const [together, setTogetherState] = useState(() => readStored(TOGETHER_KEY) !== "0");
  const instances = useInstances().data ?? [];
  const batch = useBulk().data;
  const multi = useMultiStatus().data;
  const step = useLaunchStep();

  const known = pickedGame?.placeId === placeId ? pickedGame : null;
  const looked = useGame(known ? null : (placeId ?? null)).data;
  const game = known ?? (placeId !== undefined && looked ? gameOf(looked) : null);

  const live = new Set(instances.filter(isLive).map((i) => i.accountId));
  const usable = accounts.filter((a) => launchable(a, live) === "ok");
  const chosen = usable.filter((a) => picked.includes(a.id));
  const asker = chosen.find((a) => a.main) ?? chosen[0] ?? null;
  const several = chosen.length > 1 || instances.some(isRunning);
  const target = joinTarget(placeId, join);

  const pickGame = (g: Game) => {
    setPickedGame(g);
    setPlaceId(g.placeId);
    setJoin(PUBLIC);
    setAt(2);
  };
  const pickFriend = (friend: Extract<Join, { kind: "friend" }>["friend"]) => {
    const place = friend && friendPlace(friend);
    if (place) setPlaceId(place);
    setJoin({ kind: "friend", friend });
  };
  const follow = (link: LaunchTarget) => {
    const from = joinFrom(link);
    const place = from.placeId ?? undefined;
    setPlaceId(place);
    setJoin(from.join);
    setAt(firstMissing(chosen.length, place, from.join));
  };
  const setTogether = (on: boolean) => {
    setTogetherState(on);
    writeStored(TOGETHER_KEY, on ? "1" : "0");
  };
  const toggle = (id: number) => setPicked(picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id]);
  const allOn = usable.length > 0 && usable.every((a) => picked.includes(a.id));

  const ready = [chosen.length > 0, placeId !== undefined || join.kind === "link" || (join.kind === "private" && !!join.link)];
  const blocked = launchBlocked(several, multi, batch);
  const missing = !ready[0]
    ? t("simple.nobody")
    : !target
      ? t(join.kind === "friend" ? "simple.pickFriend" : join.kind === "private" ? "servers.pickServerFirst" : "simple.pickGame")
      : null;
  const start = async () => {
    if (missing || blocked || step !== null || !target) return;
    const sameServer = join.kind === "public" && together ? "pickFirst" : "off";
    const started = chosen.length === 1 ? await launchOne(chosen[0], target) : await launchSame(chosen, target, { sameServer });
    if (!started) return;
    setAt(0);
    onStarted();
  };

  return {
    accounts, live, usable, chosen, picked, asker, toggle, allOn,
    toggleAll: () => setPicked(allOn ? [] : usable.map((a) => a.id)),
    at, setAt, ready, game, placeId, pickGame, pickFriend, follow,
    join, setJoin, together, setTogether, needsMulti: several && !multi?.active, blocked, missing, step, start,
  };
}
export type Play = ReturnType<typeof usePlay>;

type Listed = { rootPlaceId: number; name: string; iconUrl: string | null; playing: number };
export const gameOf = (g: Listed): Game => ({ placeId: g.rootPlaceId, name: g.name, iconUrl: g.iconUrl, playing: g.playing });

export function useRecents() {
  const rows = useQuery({ queryKey: ["playtime"], queryFn: api.playtimeList, staleTime: 60_000 }).data ?? [];
  return recentPlaces(rows, 6);
}

export function usePopular() {
  const q = useQuery({ queryKey: ["popular"], queryFn: api.gamesPopular, staleTime: 10 * 60_000 });
  const unique = new Map((q.data ?? []).flatMap((s) => s.games).map((g) => [g.universeId, g]));
  return { ...q, games: [...unique.values()].slice(0, 18).map(gameOf) };
}

export function useGameSearch(text: string) {
  const [q, setQ] = useState("");
  useEffect(() => {
    const timer = setTimeout(() => setQ(text.trim()), 300);
    return () => clearTimeout(timer);
  }, [text]);
  const search = useQuery({ queryKey: ["gameSearch", q.toLowerCase()], queryFn: () => api.gamesSearch(q), enabled: searchable(text) && searchable(q), staleTime: 10 * 60_000, retry: false, placeholderData: keepPreviousData });
  const settled = q === text.trim() && !search.isFetching;
  return { settled, failed: search.isError, retry: () => void search.refetch(), games: (search.data?.games ?? []).map(gameOf) };
}

export const useFriends = (id: number | undefined) =>
  useQuery({ queryKey: [...qk.join, id ?? 0], queryFn: () => api.joinCandidates(id!), enabled: id !== undefined, staleTime: 30_000 });

export const usePrivateServers = (placeId: number | undefined, id: number | undefined) =>
  useQuery({ queryKey: ["simplePrivateServers", placeId, id], queryFn: () => api.privateServersList(placeId!, id!), enabled: placeId !== undefined && id !== undefined, staleTime: 30_000, retry: false });
