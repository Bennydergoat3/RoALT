import type { ReactNode } from "react";
import { api } from "../../api";
import { useGame } from "../../data";
import { fmtNum, t, tx } from "../../i18n";
import { Button } from "../../ui/Button";
import { Input } from "../../ui/Field";
import { toast, toastError } from "../../ui/Toast";
import { GameArt } from "./parts";
import { gameOf, useGameSearch, usePopular, useRecents, type Play } from "./play";
import { isLink, SEARCH_MAX, searchable, type Game } from "./rules";

function Tile({ game, p }: { game: Game; p: Play }) {
  return (
    <button type="button" className="simple-game" aria-pressed={p.placeId === game.placeId} onClick={() => p.pickGame(game)}>
      <GameArt url={game.iconUrl} />
      <span className="simple-game-name">{game.name}</span>
      {!!game.playing && <span className="simple-dim">{tx("servers.playing", { count: game.playing, num: fmtNum(game.playing) }, { dim: (s) => s })}</span>}
    </button>
  );
}

function RecentTile({ placeId, p }: { placeId: number; p: Play }) {
  const game = useGame(placeId).data;
  return game ? <Tile game={gameOf(game)} p={p} /> : null;
}

function Shelf({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2 className="simple-sub">{title}</h2>
      <div className="simple-games">{children}</div>
    </section>
  );
}

function Found({ p, text }: { p: Play; text: string }) {
  const found = useGameSearch(text);
  return (
    <section>
      <p role="status" className="simple-dim mb-3">
        {found.failed ? t("simple.searchFailed") : found.games.length ? t("launch.search.games") : found.settled ? t("simple.searchNone") : t("launch.search.searching")}
      </p>
      {found.failed ? (
        <Button size="md" icon="refresh" onClick={found.retry}>{t("common.tryAgain")}</Button>
      ) : (
        <div className="simple-games">{found.games.map((g) => <Tile key={g.placeId} game={g} p={p} />)}</div>
      )}
    </section>
  );
}

export function GameStep({ p, text, setText }: { p: Play; text: string; setText: (s: string) => void }) {
  const recents = useRecents();
  const popular = usePopular();
  const follow = (link: string) =>
    api.targetParse(link.trim()).then((r) => {
      if (r.kind !== "target") return toast(t("app.pasteNotLink"), "error");
      setText("");
      p.follow(r.target);
    }, toastError);
  return (
    <>
      <h1 className="simple-title">{t("simple.what")}</h1>
      <form
        className="simple-search"
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (text.trim() && !searchable(text)) void follow(text);
        }}
      >
        <Input
          type="search"
          leading="search"
          data-find
          autoFocus
          autoComplete="off"
          placeholder={t("simple.search")}
          aria-label={t("simple.search")}
          value={text}
          onChange={(e) => setText(isLink(e.target.value) ? e.target.value : e.target.value.slice(0, SEARCH_MAX))}
          onPaste={(e) => {
            const pasted = e.clipboardData.getData("text/plain");
            if (!isLink(pasted)) return;
            e.preventDefault();
            void follow(pasted);
          }}
        />
      </form>
      {searchable(text) ? (
        <Found p={p} text={text} />
      ) : (
        <>
          {recents.length > 0 && <Shelf title={t("simple.lately")}>{recents.map((id) => <RecentTile key={id} placeId={id} p={p} />)}</Shelf>}
          {popular.games.length > 0 && <Shelf title={t("simple.popular")}>{popular.games.map((g) => <Tile key={g.placeId} game={g} p={p} />)}</Shelf>}
          {popular.isError && (
            <div className="flex flex-col items-start gap-3">
              <p role="status" className="simple-dim">{t("simple.searchFailed")}</p>
              <Button size="md" icon="refresh" onClick={() => void popular.refetch()}>{t("common.tryAgain")}</Button>
            </div>
          )}
        </>
      )}
    </>
  );
}
