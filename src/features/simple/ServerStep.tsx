import { useState } from "react";
import { api, asError, type JoinCandidate } from "../../api";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Switch } from "../../ui/controls";
import { Input } from "../../ui/Field";
import { Icon, type IconName } from "../../ui/Icon";
import { friendly } from "../../ui/Toast";
import { accountName, Avatar } from "../accounts/shared";
import { describeTarget } from "../launch/target";
import { Choice, GameArt, Line } from "./parts";
import { useFriends, usePrivateServers, type Play } from "./play";
import { friendHidden, friendPlace, friendRows, isPrivateLink, type Join } from "./rules";

const FRESH: Record<"public" | "friend" | "private", Join> = {
  public: { kind: "public" },
  friend: { kind: "friend", friend: null },
  private: { kind: "private", server: null, link: null },
};

function Card({ p, kind, icon, title, text }: { p: Play; kind: Join["kind"]; icon: IconName; title: string; text: string }) {
  return (
    <button type="button" className="simple-join" aria-pressed={p.join.kind === kind} onClick={() => kind !== "link" && p.join.kind !== kind && p.setJoin(FRESH[kind])}>
      <Icon name={icon} size={24} />
      <span className="simple-text">
        <span className="simple-join-name">{title}</span>
        <span className="simple-dim">{text}</span>
      </span>
    </button>
  );
}

const where = (c: JoinCandidate, here: boolean) => {
  if (here) return t("simple.friendHere");
  return c.presence.lastLocation ? t("simple.friendPlaying", { game: c.presence.lastLocation }) : t("simple.friendElsewhere");
};

function Friends({ p, picked }: { p: Play; picked: JoinCandidate | null }) {
  const q = useFriends(p.asker?.id);
  if (!p.asker) return null;
  if (q.isError) return <Failed error={q.error} onRetry={() => void q.refetch()} />;
  if (!q.data) return <p role="status" className="simple-dim">{t("simple.friendsLoading")}</p>;
  const here = p.game?.placeId ?? p.placeId;
  const rows = friendRows(q.data, here, p.chosen.map((a) => a.id));
  return (
    <section>
      <h2 className="simple-sub">{t("simple.friendsOf", { name: accountName(p.asker) })}</h2>
      {!rows.length && <p role="status" className="simple-dim">{t("simple.friendsNone")}</p>}
      {rows.map((c) => {
        const own = p.accounts.find((a) => a.id === c.accountId);
        const text = [where(c, friendPlace(c) === here), own && t("launch.join.yourAccount"), friendHidden(c) && t("simple.friendHidden")].filter(Boolean).join(" · ");
        return (
          <Choice
            key={c.userId}
            on={picked?.userId === c.userId}
            lead={own ? <Avatar account={own} size={36} /> : <span aria-hidden="true" className="simple-initial">{[...c.displayName][0]?.toUpperCase()}</span>}
            title={own ? accountName(own) : c.displayName}
            text={text}
            onPick={() => p.pickFriend(c)}
          />
        );
      })}
    </section>
  );
}

function Failed({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  return (
    <div className="flex flex-col items-start gap-3">
      <p role="alert" className="alert">{friendly(asError(error))}</p>
      <Button size="md" icon="refresh" onClick={onRetry}>{t("common.tryAgain")}</Button>
    </div>
  );
}

function PrivateServers({ p, join }: { p: Play; join: Extract<Join, { kind: "private" }> }) {
  const q = usePrivateServers(p.placeId, p.asker?.id);
  const [text, setText] = useState("");
  const [bad, setBad] = useState(false);
  const read = (value: string) => {
    setText(value);
    setBad(false);
    p.setJoin(FRESH.private);
    if (!value.trim()) return;
    api.targetParse(value.trim()).then(
      (r) => {
        const link = r.kind === "target" && isPrivateLink(r.target) ? r.target : null;
        setBad(!link);
        if (link) p.setJoin({ kind: "private", server: null, link });
      },
      () => setBad(true),
    );
  };
  const rows = (q.data?.servers ?? []).filter((s) => s.accessCode);
  return (
    <section className="flex flex-col gap-3">
      <Input leading="link" placeholder={t("simple.pasteLink")} aria-label={t("simple.pasteLink")} aria-describedby={bad ? "simple-bad-link" : undefined} autoComplete="off" value={text} invalid={bad} onChange={(e) => read(e.target.value)} />
      {bad && <p id="simple-bad-link" role="alert" className="text-[13px] text-attention">{t("simple.notPrivateLink")}</p>}
      {join.link && <p role="status" className="simple-dim">{describeTarget(join.link, p.game?.name).kind} · {t("simple.linkReady")}</p>}
      {p.asker && p.placeId !== undefined && (
        <div>
          {q.isError ? (
            <Failed error={q.error} onRetry={() => void q.refetch()} />
          ) : !q.data ? (
            <p role="status" className="simple-dim">{t("servers.loadingServers")}</p>
          ) : !rows.length ? (
            <p className="simple-dim">{t("servers.noPrivate", { name: accountName(p.asker) })}</p>
          ) : (
            rows.map((s) => (
              <Choice
                key={s.vipServerId}
                on={join.server?.vipServerId === s.vipServerId}
                lead={<span aria-hidden="true" className="simple-initial"><Icon name="lock" size={15} /></span>}
                title={s.name || t("servers.unnamed")}
                text={[t("simple.seats", { n: s.playing, max: s.maxPlayers }), s.ownerName && t("servers.byCreator", { creator: s.ownerName })].filter(Boolean).join(" · ")}
                onPick={() => {
                  setText("");
                  setBad(false);
                  p.setJoin({ kind: "private", server: s, link: null });
                }}
              />
            ))
          )}
          {rows.length > 0 && p.chosen.length > 1 && <p className="simple-dim mt-2">{t("servers.accessCheckedFor", { name: accountName(p.asker) })}</p>}
        </div>
      )}
    </section>
  );
}

export function ServerStep({ p }: { p: Play }) {
  const name = p.game?.name ?? (p.join.kind === "link" ? describeTarget(p.join.target).kind : p.placeId !== undefined ? t("dashboard.place", { id: p.placeId }) : t("servers.privateServer"));
  return (
    <>
      <div className="flex items-center gap-4">
        <GameArt url={p.game?.iconUrl} size={72} />
        <div className="min-w-0">
          <h1 className="simple-title" tabIndex={-1}>{name}</h1>
          <p className="simple-dim">{t("simple.how")}</p>
        </div>
      </div>
      <div className="simple-joins" role="group" aria-label={t("simple.how")}>
        {p.join.kind === "link" && <Card p={p} kind="link" icon="link" title={t("simple.linked")} text={t("simple.linkedText")} />}
        <Card p={p} kind="public" icon="globe" title={t("simple.any")} text={t("simple.anyText")} />
        <Card p={p} kind="friend" icon="accounts" title={t("simple.friend")} text={t("simple.friendText")} />
        <Card p={p} kind="private" icon="lock" title={t("servers.privateServer")} text={t("simple.privateText")} />
      </div>
      {p.join.kind === "public" && p.chosen.length > 1 && (
        <Line label={t("simple.together")} hint={t("simple.togetherText")}>
          <Switch label={t("simple.together")} checked={p.together} onChange={p.setTogether} />
        </Line>
      )}
      {p.join.kind === "friend" && <Friends p={p} picked={p.join.friend} />}
      {p.join.kind === "private" && <PrivateServers p={p} join={p.join} />}
    </>
  );
}
