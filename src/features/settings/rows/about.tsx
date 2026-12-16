import { useEffect, useState } from "react";
import { replayOnboarding } from "../../onboarding/replay";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { api, events, type CopyState } from "../../../api";
import { qk, useExtras, useQaStatus } from "../../../data";
import { fmtDate, fmtList, fmtNum, t } from "../../../i18n";
import { Skeleton } from "../../../ui/Bits";
import { Button } from "../../../ui/Button";
import { Segmented, Switch } from "../../../ui/controls";
import { Dialog } from "../../../ui/Dialog";
import { ago } from "../../accounts/shared";
import { DonateDialog } from "../../donate/DonateDialog";
import { DISCORD_INVITE } from "../../donate/links";
import { ActionButton } from "../kit/ActionButton";
import { useRow } from "../kit/rowError";
import { SettingRow } from "../kit/SettingRow";
import { unhideUpdate } from "../UpdateBanner";
import { BackToStable } from "../../qa/BackToStable";
import { ProfileCode } from "../../qa/ProfileCode";

const RELEASES = "https://github.com/inspectsoftware/RoALT/releases";

function SelfUpdate() {
  const row = useRow();
  const qc = useQueryClient();
  const [busy, setBusy] = useState(false);
  async function check() {
    setBusy(true);
    row.setError(null);
    row.setResult(null);
    try {
      const u = await api.selfUpdateCheck();
      unhideUpdate();
      qc.setQueryData(qk.appUpdate, u);
      row.setResult(u.available ? t("settings.updateAvailable", { version: u.available }) : t("settings.upToDate"));
    } catch (e) {
      row.fail(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <ActionButton busy={busy} label={t("settings.checkNow")} busyLabel={t("settings.checking")} onRun={() => void check()} />
      <Switch label={t("settings.selfUpdate")} checked={row.ctx.s.selfUpdate} onChange={(selfUpdate) => void row.write({ selfUpdate })} describedBy={row.describedBy} />
    </>
  );
}

export function SelfUpdateRow() {
  return (
    <SettingRow id="selfUpdate">
      <SelfUpdate />
    </SettingRow>
  );
}

function ReleaseChannel() {
  const row = useRow();
  const qc = useQueryClient();
  const status = useQaStatus().data;
  const [waiting, setWaiting] = useState(false);
  const [asking, setAsking] = useState(false);
  const [switching, setSwitching] = useState(false);
  const { setError } = row;
  useEffect(() => {
    const failed = events.onQaFailed((message) => {
      setWaiting(false);
      setSwitching(false);
      setError(message);
    });
    const started = events.onQaSwitching(() => setSwitching(true));
    return () => {
      void failed.then((un) => un());
      void started.then((un) => un());
    };
  }, [setError]);
  const userId = status?.user?.id;
  useEffect(() => setWaiting(false), [userId]);
  if (!status) return null;
  const qa = !!status.user || status.build;
  async function pick(channel: "stable" | "qa") {
    if ((channel === "qa") === qa || !status) return;
    row.setError(null);
    try {
      if (status.build) return setAsking(true);
      if (channel === "stable") return void qc.setQueryData(qk.qa, await api.qaSignOut());
      setWaiting(true);
      await api.qaSignIn();
    } catch (e) {
      setWaiting(false);
      row.fail(e);
    }
  }
  return (
    <>
      {waiting && !qa && <span className="text-fg-3">{t("qa.lock.waiting")}</span>}
      {waiting && !qa && <ProfileCode />}
      {switching && <span className="text-fg-3">{t("qa.switching")}</span>}
      <Segmented
        label={t("settings.releaseChannel")}
        value={qa ? "qa" : "stable"}
        options={[{ value: "stable", label: t("settings.channel.stable") }, { value: "qa", label: t("settings.channel.qa") }]}
        onChange={(c) => void pick(c)}
      />
      <BackToStable status={status} open={asking} onClose={() => setAsking(false)} />
    </>
  );
}

export function ReleaseChannelRow() {
  const user = useQaStatus().data?.user;
  return (
    <SettingRow id="releaseChannel" detail={user ? <span data-private>{t("settings.channel.signedIn", { name: user.name })}</span> : undefined}>
      <ReleaseChannel />
    </SettingRow>
  );
}

function Releases() {
  const row = useRow();
  return (
    <Button size="md" iconEnd="external" aria-describedby={row.describedBy} onClick={() => openUrl(RELEASES).catch(row.fail)}>
      {t("settings.openReleases")}
    </Button>
  );
}

export function VersionRow() {
  const version = import.meta.env.APP_VERSION;
  return (
    <SettingRow id="version" name={`RoALT ${version}`} title={<span className="set-label">RoALT <span className="mono">{version}</span></span>} detail={t("settings.olderVersions")}>
      <Releases />
    </SettingRow>
  );
}

export function ReplayTourRow() {
  return (
    <SettingRow id="replayTour">
      <Button size="md" onClick={replayOnboarding}>{t("onboarding.replayButton")}</Button>
    </SettingRow>
  );
}

function Support() {
  const row = useRow();
  const [donating, setDonating] = useState(false);
  return (
    <>
      <Button size="md" iconEnd="external" onClick={() => openUrl(DISCORD_INVITE).catch(row.fail)}>{t("app.joinDiscord")}</Button>
      <Button size="md" icon="heart" onClick={() => setDonating(true)}>{t("donate.button")}</Button>
      <DonateDialog open={donating} onClose={() => setDonating(false)} />
    </>
  );
}

export function SupportRow() {
  const names = useExtras(true).data?.supporters;
  const detail = names && (names.length ? t("settings.supporters", { names: fmtList(names) }) : t("settings.supportersNone"));
  return (
    <SettingRow id="support" title={<span className="set-label">{t("donate.title")}</span>} detail={detail}>
      <Support />
    </SettingRow>
  );
}

const useSelfHash = () => useQuery({ queryKey: qk.selfHash, queryFn: () => api.selfVerify(false), staleTime: Infinity });

function VerifyCopy() {
  const row = useRow();
  const sha = useSelfHash().data?.sha256;
  const [busy, setBusy] = useState(false);
  async function check() {
    setBusy(true);
    row.setError(null);
    row.setResult(null);
    try {
      const c = await api.selfVerify(true);
      const say = (s: CopyState | null) => t(`settings.verifyCopy.${s ?? "unlisted"}`, { version: c.version });
      if (c.state === "mismatch") row.setError(say(c.state));
      else row.setResult(say(c.state));
    } catch (e) {
      row.fail(e);
    } finally {
      setBusy(false);
    }
  }
  return (
    <>
      <ActionButton busy={busy} label={t("settings.verifyCopyCheck")} busyLabel={t("settings.checking")} describedBy={row.describedBy} onRun={() => void check()} />
      {sha && (
        <>
          <Button size="md" icon="copy" onClick={() => writeText(sha).then(() => row.setResult(t("debug.copied")), row.fail)}>{t("common.copy")}</Button>
          <Button size="md" iconEnd="external" onClick={() => openUrl(`https://www.virustotal.com/gui/file/${sha}`).catch(row.fail)}>VirusTotal</Button>
        </>
      )}
    </>
  );
}

export function VerifyCopyRow() {
  const sha = useSelfHash().data?.sha256;
  const detail = sha ? <span className="mono truncate block selectable" title={sha}>SHA-256 {sha}</span> : <Skeleton width={220} height={10} />;
  return (
    <SettingRow id="verifyCopy" detail={detail}>
      <VerifyCopy />
    </SettingRow>
  );
}

const useLedger = () => useQuery({ queryKey: qk.networkLedger, queryFn: api.networkLedger, staleTime: 0 });

function RequestsButton() {
  const row = useRow();
  const [open, setOpen] = useState(false);
  const ledger = useLedger();
  function show() {
    void ledger.refetch();
    setOpen(true);
  }
  const rows = ledger.data;
  return (
    <>
      <Button size="md" aria-describedby={row.describedBy} onClick={show}>{t("settings.vaultActivityShow")}</Button>
      <Dialog open={open} onClose={() => setOpen(false)} title={t("settings.requests")} width={560}>
        <div className="dlg-body scroll max-h-[60vh]">
          {!rows ? (
            <Skeleton width="100%" height={120} />
          ) : !rows.length ? (
            <p className="text-fg-2">{t("news.empty")}</p>
          ) : (
            <table className="w-full text-[13px]">
              <thead className="text-fg-2">
                <tr>
                  <th scope="col" className="text-start font-medium pb-1.5">{t("settings.requestsHost")}</th>
                  <th scope="col" className="text-start font-medium pb-1.5">{t("settings.requestsFeature")}</th>
                  <th scope="col" className="text-end font-medium pb-1.5">{t("settings.requestsCount")}</th>
                  <th scope="col" className="text-end font-medium pb-1.5">{t("settings.requestsLast")}</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => (
                  <tr key={`${r.host} ${r.feature}`} className="border-t border-line">
                    <td className="mono py-1.5 pe-3 selectable break-all">{r.host}</td>
                    <td className="py-1.5 pe-3">{t(`settings.requests.feature.${r.feature}`)}</td>
                    <td className="py-1.5 pe-3 text-end tabular-nums">{fmtNum(r.count)}</td>
                    <td className="py-1.5 text-end tabular-nums whitespace-nowrap" data-tip={fmtDate(r.lastAt, { hour: "numeric", minute: "2-digit", second: "2-digit" })} tabIndex={0}>{ago(r.lastAt)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        <div className="dlg-foot">
          <Button onClick={() => setOpen(false)} data-autofocus>{t("common.close")}</Button>
        </div>
      </Dialog>
    </>
  );
}

export function RequestsRow() {
  const hosts = useLedger().data;
  const detail = hosts && t("settings.requestsHosts", { n: new Set(hosts.map((h) => h.host)).size });
  return (
    <SettingRow id="requests" detail={detail}>
      <RequestsButton />
    </SettingRow>
  );
}
