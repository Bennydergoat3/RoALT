import { useId, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, asError, type AccountInfo, type AccountPatch, type AccountSummary, type Group, type Instance, type Presence, type ServerVisit } from "../../api";
import { browseAs } from "../../app/navigation";
import { groupColor, qk, useAccountInfo, useBulk, useInstances, useMultiStatus, useSettings, useUpdateAccount } from "../../data";
import { fmtDate, fmtList, t, type Key } from "../../i18n";
import { Chip, Disclosure, Skeleton } from "../../ui/Bits";
import { Button } from "../../ui/Button";
import { Switch } from "../../ui/controls";
import { Morph } from "../../ui/motion";
import { num, StatGrid, type Stat } from "../../ui/StatGrid";
import { copyText, friendly, toastError } from "../../ui/Toast";
import { launchBlocked, launchOne, useLaunchStep } from "../launch/launchQueue";
import { STATES } from "../launch/Running";
import { Limiteds } from "./Limiteds";
import { checkup, type Check, type CheckState } from "./checkup";
import { accountAge, ago, formatDate, PresenceStatus, StandingTag, Status } from "./shared";
import { signInAgain } from "./SignInAgainDialog";

const NO_ANSWER: Key = "accounts.detail.noAnswer";
const STAGE_SHAPE: Record<Instance["state"], "ring" | "dot" | "diamond"> = { starting: "ring", joining: "ring", inGame: "dot", disconnected: "diamond", exited: "ring" };

const openLink = (url: string) => openUrl(url).catch(toastError);

export function Section({ label, children }: { label?: string; children: ReactNode }) {
  return (
    <section className="acc-sec">
      {label && <h3 className="label text-fg-2">{label}</h3>}
      {children}
    </section>
  );
}

export function Row({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
      <span className="flex-[1_1_150px] min-w-0 flex flex-col gap-0.5 break-words">
        <span className="font-medium">{label}</span>
        {hint && <span className="text-[13px] text-fg-3">{hint}</span>}
      </span>
      <span className="ms-auto flex-none">{children}</span>
    </div>
  );
}

export function StatusLine({ account: a, checking, onValidate }: { account: AccountSummary; checking: boolean; onValidate?: () => void }) {
  return (
    <div className="flex items-center justify-between gap-3 min-h-7">
      <span className="flex items-center gap-2 min-w-0">
        <span className="flex-none">
          <Status status={a.status} checking={checking} swap />
        </span>
        <StandingTag account={a} />
        <span className="meta truncate">
          {a.statusCheckedAt ? t("accounts.detail.checked", { when: ago(a.statusCheckedAt) }) : t("accounts.notValidated")}
          {a.refreshedAt ? ` · ${t("accounts.detail.refreshed", { when: ago(a.refreshedAt) })}` : ""}
        </span>
      </span>
      {onValidate && (
        <Button size="sm" variant="ghost" icon="refresh" busy={checking} onClick={onValidate}>
          {t("accounts.menu.validate")}
        </Button>
      )}
    </div>
  );
}

export function DetailOverview({ account: a, groups, checking, instance, onValidate, onLaunch, onRemove }: {
  account: AccountSummary;
  groups: Group[];
  checking: boolean;
  instance?: Instance;
  onValidate: () => void;
  onLaunch: () => void;
  onRemove: () => void;
}) {
  const info = useAccountInfo(a.id);
  const d = info.data?.userId === a.userId ? info.data : undefined;
  const infoError = info.isError && !d && (
    <div className="flex flex-col items-start gap-3">
      <p role="alert" className="alert">{friendly(asError(info.error))}</p>
      <Button size="md" icon="refresh" busy={info.isFetching} onClick={() => info.refetch()}>
        {t("common.tryAgain")}
      </Button>
    </div>
  );

  return (
    <>
      <Section>
        <StatusLine account={a} checking={checking} onValidate={a.status !== "unknown" ? onValidate : undefined} />
        {instance ? (
          <div className="flex items-center justify-between gap-3">
            <span className="flex items-center gap-2 min-w-0 text-fg-2">
              <span aria-hidden="true" className="status-mark" data-shape={STAGE_SHAPE[instance.state]} style={{ color: STATES[instance.state][1] }} />
              <span className="truncate">
                {t("play.already")} · {STATES[instance.state][0]}
              </span>
            </span>
            <Button size="md" icon="monitor" onClick={() => api.instanceShow(instance.id, "focus").catch(toastError)}>
              {t("home.show")}
            </Button>
          </div>
        ) : a.status === "valid" ? (
          <Button icon="play" block onClick={onLaunch}>
            {t("common.playEllipsis")}
          </Button>
        ) : a.status === "unknown" ? (
          <Button icon="refresh" block busy={checking} onClick={onValidate}>
            {t("accounts.menu.validate")}
          </Button>
        ) : (
          <Button icon="signin" block onClick={() => signInAgain([a.id])}>
            {t("accounts.detail.signInAgain")}
          </Button>
        )}
        {a.standing === "warned" && (
          <Button size="md" iconEnd="external" onClick={() => browseAs(a.id, "not-approved")}>
            {t("accounts.standing.open")}
          </Button>
        )}
      </Section>

      <Section label={t("accounts.detail.presence")}>
        {d ? <PresenceBlock p={d.presence} /> : infoError || <Skeleton width={160} height={18} />}
      </Section>

      <RecentServers account={a} playing={!!instance} />
      <Organise account={a} groups={groups} />

      {a.main && d && (
        <Section label={t("accounts.checkup.title")}>
          <Checkup account={a} d={d} />
        </Section>
      )}

      <Section>
        <Disclosure summary={t("accounts.detail.more")}>
          <RobloxDetails account={a} d={d} loading={!d && !info.isError} failed={!!infoError} fetching={info.isFetching} />
        </Disclosure>
      </Section>

      <Section>
        <Button variant="danger" icon="trash" block onClick={onRemove}>
          {t("accounts.detail.removeEllipsis")}
        </Button>
      </Section>
    </>
  );
}

export function PresenceBlock({ p }: { p: Presence | null }) {
  if (!p) return <span className="text-fg-3">{t(NO_ANSWER)}</span>;
  if (p.kind !== "inGame") return <PresenceStatus presence={p} />;
  const job = p.gameId;
  const place = p.placeId;
  return (
    <div className="flex flex-col gap-2 min-w-0">
      <PresenceStatus presence={p} />
      {place !== null && (
        <span className="mono text-xs text-fg-3 truncate selectable">
          {job ? t("accounts.detail.placeJob", { place, job: `${job.slice(0, 8)}…${job.slice(-4)}` }) : t("accounts.detail.place", { place })}
        </span>
      )}
      {(place !== null || job) && (
        <div className="flex flex-wrap gap-2">
          {place !== null && (
            <Button size="md" iconEnd="external" onClick={() => openLink(`https://www.roblox.com/games/${place}`)}>
              {t("accounts.detail.openGame")}
            </Button>
          )}
          {job && (
            <Button size="md" icon="copy" onClick={() => copyText(job, t("accounts.detail.jobIdCopied"))}>
              {t("accounts.detail.copyJobId")}
            </Button>
          )}
        </div>
      )}
    </div>
  );
}

export function RecentServers({ account: a, playing }: { account: AccountSummary; playing: boolean }) {
  const history = useQuery({ queryKey: qk.serverHistory(a.id), queryFn: () => api.serverHistory(a.id), staleTime: 0, refetchInterval: 60_000 });
  const multi = useMultiStatus().data;
  const batch = useBulk().data;
  const others = (useInstances().data ?? []).some((i) => i.state !== "exited" && i.accountId !== a.id);
  const step = useLaunchStep();
  const blocked = playing ? t("play.already") : (step ?? launchBlocked(others, multi, batch));
  const [joining, setJoining] = useState<string | null>(null);
  const reasonId = useId();

  if (history.isPending) {
    return (
      <Section label={t("accounts.history.title")}>
        {[0, 1].map((i) => (
          <span key={i} className="flex items-center justify-between gap-3" aria-hidden="true">
            <Skeleton width={i ? 110 : 150} height={14} />
            <Skeleton width={64} height={28} radius={999} />
          </span>
        ))}
      </Section>
    );
  }
  const list = history.data?.slice(0, 10) ?? [];
  if (!list.length) return null;

  const rejoin = (v: ServerVisit) => {
    setJoining(v.jobId);
    launchOne(a, { kind: "server", placeId: v.placeId, jobId: v.jobId }).finally(() => setJoining(null));
  };
  const stop = blocked !== null || joining !== null;
  return (
    <Section label={t("accounts.history.title")}>
      <ul className="flex flex-col gap-2.5">
        {list.map((v) => (
          <li key={`${v.jobId}-${v.joinedAt}`} className="flex items-center justify-between gap-3">
            <ServerName visit={v} />
            {v.private ? (
              <span className="flex-none text-[12px] text-fg-3">{t("accounts.history.private")}</span>
            ) : (
              <Button
                size="sm"
                busy={joining === v.jobId}
                aria-disabled={stop || undefined}
                aria-describedby={blocked ? reasonId : undefined}
                onClick={() => !stop && rejoin(v)}
              >
                {t("accounts.history.rejoin")}
              </Button>
            )}
          </li>
        ))}
      </ul>
      {blocked && (
        <p id={reasonId} className="meta">
          {blocked}
        </p>
      )}
    </Section>
  );
}

function ServerName({ visit: v }: { visit: ServerVisit }) {
  const game = useQuery({ queryKey: qk.game(v.placeId), queryFn: () => api.gameInfo(v.placeId) }).data;
  return (
    <span className="flex flex-col min-w-0">
      <span className="truncate">{game?.name ?? t("dashboard.place", { id: v.placeId })}</span>
      <span className="mono text-[12px] text-fg-3">{ago(v.joinedAt)}</span>
    </span>
  );
}

function Organise({ account: a, groups }: { account: AccountSummary; groups: Group[] }) {
  const update = useUpdateAccount();
  const save = (patch: AccountPatch) => update.mutate({ id: a.id, patch });
  const [alias, setAlias] = useState(a.alias);
  const [notes, setNotes] = useState(a.notes);
  const groupsId = useId();

  const toggleGroup = (gid: number) =>
    save({ groupIds: a.groupIds.includes(gid) ? a.groupIds.filter((x) => x !== gid) : [...a.groupIds, gid] });

  return (
    <Section>
      <label className="flex flex-col gap-1.5">
        <span className="label">{t("accounts.detail.alias")}</span>
        <input
          className="field"
          value={alias}
          placeholder={a.displayName}
          maxLength={64}
          onChange={(e) => setAlias(e.target.value)}
          onBlur={() => alias.trim() !== a.alias && save({ alias: alias.trim() })}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape" && alias !== a.alias) {
              e.stopPropagation();
              setAlias(a.alias);
            }
          }}
        />
      </label>
      <div className="flex flex-col gap-1.5">
        <span className="label" id={groupsId}>{t("accounts.groups.title")}</span>
        {groups.length === 0 ? (
          <span className="meta">{t("accounts.noGroupsMenu")}</span>
        ) : (
          <div className="flex flex-wrap gap-1.5" role="group" aria-labelledby={groupsId}>
            {groups.map((g) => (
              <Chip key={g.id} small pressed={a.groupIds.includes(g.id)} dot={groupColor(g)} onClick={() => toggleGroup(g.id)}>
                {g.name}
              </Chip>
            ))}
          </div>
        )}
      </div>
      <Row label={t("accounts.detail.favourite")}>
        <Switch label={t("accounts.detail.favourite")} checked={a.favourite} onChange={(favourite) => save({ favourite })} />
      </Row>
      <div className="flex flex-col gap-1">
        <Row label={t("accounts.detail.main")}>
          <Switch label={t("accounts.detail.main")} checked={a.main} onChange={(main) => save({ main })} />
        </Row>
        <Disclosure summary={t("settings.moreAbout", { label: t("accounts.detail.main") })}>{t("accounts.detail.mainHint")}</Disclosure>
      </div>
      <label className="flex flex-col gap-1.5">
        <span className="label">{t("accounts.detail.notes")}</span>
        <textarea className="field" rows={3} value={notes} maxLength={2000} onChange={(e) => setNotes(e.target.value)} onBlur={() => notes !== a.notes && save({ notes })} />
      </label>
    </Section>
  );
}

function RobloxDetails({ account: a, d, loading, failed, fetching }: { account: AccountSummary; d?: AccountInfo; loading: boolean; failed: boolean; fetching: boolean }) {
  const qc = useQueryClient();
  const refresh = useMutation({
    mutationFn: () => api.accountInfo(a.id, true),
    onSuccess: (fresh) => {
      qc.setQueryData(qk.info(a.id), fresh);
      qc.invalidateQueries({ queryKey: qk.headshots });
    },
  });
  return (
    <div className="flex flex-col gap-4 pt-2">
      <div className="flex items-center justify-between gap-2">
        <span className="meta">{d ? t("accounts.detail.updated", { when: ago(d.fetchedAt) }) : failed ? t("accounts.detail.notLoaded") : t("common.loading")}</span>
        <Button size="sm" variant="ghost" icon="refresh" busy={refresh.isPending || fetching} onClick={() => !refresh.isPending && refresh.mutate()}>
          {t("accounts.detail.refresh")}
        </Button>
      </div>
      {d && d.unavailable.length > 0 && <p className="meta">{t("accounts.detail.unavailable", { parts: fmtList(d.unavailable.map(partName)) })}</p>}
      {d ? <Info d={d} /> : loading && <InfoSkeleton />}
      {d && !a.main && (
        <div className="flex flex-col gap-1.5">
          <span className="label text-fg-2">{t("accounts.checkup.title")}</span>
          <Checkup account={a} d={d} />
        </div>
      )}
      <Limiteds account={a} />
      <p className="meta">{t("accounts.detail.addedOn", { date: formatDate(a.createdAt) })}</p>
    </div>
  );
}

function Info({ d }: { d: AccountInfo }) {
  const streamer = useSettings().data?.streamerMode ?? false;
  const joined = d.created ? new Date(d.created) : null;
  const when = joined && !Number.isNaN(joined.getTime()) ? joined : null;
  const stats: Stat[] = [
    num("accounts.detail.robux", d.robux),
    num("accounts.detail.friends", d.friends),
    num("accounts.detail.followers", d.followers),
    num("accounts.detail.following", d.following),
    ["accounts.detail.joined", when ? fmtDate(when, { month: "short", year: "numeric" }) : null, when ? fmtDate(when, { dateStyle: "long" }) : undefined],
    ["accounts.detail.age", d.created ? accountAge(d.created) : null],
  ];
  const b = badges(d);
  return (
    <>
      {b.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {b.map((x) => (
            <span key={x.label} className="tag" style={x.tone ? { color: TONE[x.tone] } : undefined}>
              {x.label}
            </span>
          ))}
        </div>
      )}
      <StatGrid stats={stats} privates={streamer ? ["accounts.detail.robux"] : []} />
      {d.description.trim() && <About text={d.description} />}
    </>
  );
}

const TONE = { on: "var(--fg)", warn: "var(--attention)" } as const;
type Badge = { label: string; tone?: keyof typeof TONE };

function badges(d: AccountInfo): Badge[] {
  const out: Badge[] = [];
  if (d.isBanned) out.push({ label: t("accounts.badge.banned"), tone: "warn" });
  if (d.subscription === "plus") out.push({ label: t("accounts.badge.plus"), tone: "on" });
  if (d.subscription === "premium") out.push({ label: t("accounts.badge.premium"), tone: "on" });
  if (d.verifiedBadge) out.push({ label: t("accounts.badge.verified"), tone: "on" });
  if (d.ageChecked !== null) out.push(d.ageChecked ? { label: t("accounts.badge.ageChecked"), tone: "on" } : { label: t("accounts.badge.ageNotChecked") });
  return out;
}

const CHECK_LABEL: Record<Check["id"], Key> = {
  twoStep: "accounts.checkup.twoStep",
  recovery: "accounts.checkup.recovery",
  email: "accounts.checkup.email",
  pin: "accounts.checkup.pin",
};
const CHECK_MARK: Record<CheckState, ["dot" | "diamond" | "ring", string, Key]> = {
  ok: ["dot", "var(--ok)", "accounts.checkup.ok"],
  missing: ["diamond", "var(--attention)", "accounts.checkup.missing"],
  unknown: ["ring", "var(--fg-3)", "accounts.checkup.unknown"],
};

function Checkup({ account: a, d }: { account: AccountSummary; d: AccountInfo }) {
  return (
    <div className="flex flex-col gap-2.5">
      {a.main && <p className="meta">{t("accounts.checkup.recommended")}</p>}
      {checkup(d).map((c) => {
        const [shape, color, word] = CHECK_MARK[c.state];
        return (
          <div key={c.id} className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1.5">
            <span className="flex-[1_1_150px] min-w-0 flex items-center gap-2">
              <span aria-hidden="true" className="status-mark" data-shape={shape} style={{ color }} />
              <span className="min-w-0 flex flex-col break-words">
                <span>{t(CHECK_LABEL[c.id])}</span>
                {c.id === "recovery" && <span className="text-[13px] text-fg-3">{t("accounts.checkup.recoveryHint")}</span>}
              </span>
            </span>
            <span className="ms-auto flex flex-none items-center gap-2">
              <span className="text-fg-2" title={c.state === "unknown" ? t(NO_ANSWER) : undefined}>{t(word)}</span>
              {c.state === "missing" && (
                <Button size="sm" iconEnd="external" onClick={() => browseAs(a.id, c.fix)}>
                  {t("accounts.checkup.fix")}
                </Button>
              )}
            </span>
          </div>
        );
      })}
    </div>
  );
}

function About({ text }: { text: string }) {
  const p = useRef<HTMLParagraphElement>(null);
  const [cut, setCut] = useState(false);
  const [more, setMore] = useState(false);
  useLayoutEffect(() => {
    const el = p.current;
    if (el) setCut(el.scrollHeight > el.clientHeight + 1);
  }, [text]);
  return (
    <div className="flex flex-col gap-1.5">
      <span className="label text-fg-2">{t("accounts.detail.about")}</span>
      <Morph axis="height">
        <p ref={p} className={`whitespace-pre-line break-words text-fg selectable ${more ? "" : "line-clamp-3"}`}>{text}</p>
      </Morph>
      {cut && (
        <button type="button" className="linkbtn self-start text-[12px] text-fg-3" aria-expanded={more} onClick={() => setMore(!more)}>
          {more ? t("accounts.detail.showLess") : t("accounts.detail.showMore")}
        </button>
      )}
    </div>
  );
}

function InfoSkeleton() {
  return (
    <div aria-busy="true" aria-label={t("accounts.detail.loadingInfo")} className="flex flex-col gap-4">
      <span className="flex gap-1.5">
        {[56, 64, 96].map((w) => (
          <Skeleton key={w} width={w} height={22} radius={999} />
        ))}
      </span>
      <span className="grid grid-cols-3 gap-3">
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <Skeleton key={i} width={52} height={30} />
        ))}
      </span>
    </div>
  );
}

const PARTS: Record<string, Key> = {
  profile: "accounts.part.profile",
  avatar: "accounts.part.avatar",
  robux: "accounts.part.robux",
  friends: "accounts.part.friends",
  presence: "accounts.part.presence",
  email: "accounts.part.email",
  "2-step": "accounts.part.twoStep",
  subscription: "accounts.part.subscription",
  pin: "accounts.part.pin",
  phone: "accounts.part.phone",
  age: "accounts.part.age",
};
const partName = (id: string) => (PARTS[id] ? t(PARTS[id]) : id);
