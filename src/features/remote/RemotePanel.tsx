import "./remote.css";
import { useEffect, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, type RemoteRole, type RemoteState } from "../../api";
import { qk, useRemote, useSetSettings, useSettings } from "../../data";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Segmented, Switch } from "../../ui/controls";
import { Input } from "../../ui/Field";
import { StatusPill } from "../../ui/Status";
import { toast, toastError } from "../../ui/Toast";
import { ago } from "../accounts/shared";
import { RiskTag } from "../settings/kit/RiskTag";
import { SettingSection } from "../settings/kit/SettingSection";
import { requestNavigation } from "../../app/navigation";
import { hostOf, OFFICIAL_RELAY } from "../settings/rows/developer";
import { PairDialog } from "./PairDialog";


function statusLabel(state: RemoteState, active: number, error: string | null, paused: boolean): { text: string; tone: "on" | "warn" | "err" | "off" } {
  if (paused && state !== "off") return { text: t("remote.status.pausedByUser"), tone: "warn" };
  switch (state) {
    case "off":
      return { text: t("remote.status.off"), tone: "off" };
    case "idle":
      return { text: t("remote.status.idle"), tone: "off" };
    case "connecting":
      return { text: t("remote.status.connecting"), tone: "warn" };
    case "connected":
      return { text: active > 0 ? t("remote.status.viewing", { n: active }) : t("remote.status.connected"), tone: "on" };
    case "pausedPublic":
      return { text: t("remote.status.paused"), tone: "warn" };
    case "error":
      return { text: error ? t("remote.status.error", { why: error }) : t("remote.status.retrying"), tone: "err" };
  }
}

export function RemotePanel({ block }: { block?: string }) {
  const qc = useQueryClient();
  const settings = useSettings().data;
  const setSettings = useSetSettings();
  const remote = useRemote().data;

  const [pcName, setPcName] = useState("");
  const [pairOpen, setPairOpen] = useState(false);
  const [startingPair, setStartingPair] = useState(false);

  useEffect(() => {
    if (!settings) return;
    setPcName(settings.remote.pcName);
  }, [settings?.remote.pcName]);

  useEffect(() => {
    if (pairOpen && remote && !remote.pairing && !startingPair) {
      setPairOpen(false);
    }
  }, [pairOpen, remote?.pairing, startingPair]);

  if (!settings) return null;
  const r = settings.remote;
  const paused = remote?.paused ?? false;
  const info = statusLabel(remote?.state ?? (r.enabled ? "connecting" : "off"), remote?.activeViewers ?? 0, remote?.error ?? null, paused);

  const saveRemote = (patch: Partial<typeof r>) => {
    setSettings.mutate({ remote: { ...r, ...patch } }, { onSuccess: () => void qc.invalidateQueries({ queryKey: qk.remote }) });
  };

  const startPair = async () => {
    if ((remote?.devices.length ?? 0) >= 64) {
      toast(t("remote.tooMany"), "error");
      return;
    }
    setStartingPair(true);
    setPairOpen(true);
    try {
      await api.remotePairStart();
      await qc.invalidateQueries({ queryKey: qk.remote });
    } catch (e) {
      setPairOpen(false);
      toastError(e);
    } finally {
      setStartingPair(false);
    }
  };

  const setPaused = (next: boolean) => {
    api.remoteSetPaused(next).then(() => {
      void qc.invalidateQueries({ queryKey: qk.remote });
      toast(next ? t("remote.paused") : t("remote.resumed"));
    }, toastError);
  };

  const revoke = async (id: string, label: string) => {
    try {
      await api.remoteDeviceRevoke(id);
      await qc.invalidateQueries({ queryKey: qk.remote });
      toast(t("remote.revoked", { name: label }));
    } catch (e) {
      toastError(e);
    }
  };

  const testAlert = (id: string) => {
    api.remotePushTest(id).then(() => toast(t("remote.testSent")), toastError);
  };

  const setRole = async (id: string, role: RemoteRole) => {
    try {
      await api.remoteDeviceUpdate(id, undefined, role);
      await qc.invalidateQueries({ queryKey: qk.remote });
    } catch (e) {
      toastError(e);
    }
  };

  return (
    <SettingSection sub label="settings.section.remote" block={block}>
      <div className="remote-card">
        <div className="remote-head">
          <div>
            <div className="set-title" style={{ fontSize: 14, fontWeight: 600, color: "var(--fg)" }}>
              {t("remote.title")}
              <RiskTag k="remoteInput" />
            </div>
            <div style={{ fontSize: 12.5, color: "var(--fg-2)", marginTop: 2 }}>{t("remote.text")}</div>
          </div>
          <Switch label={t("remote.title")} checked={r.enabled} onChange={(enabled) => saveRemote({ enabled })} />
        </div>

        <div className="remote-status-row">
          <span className={`remote-dot ${info.tone === "on" ? "is-on" : info.tone === "warn" ? "is-warn" : info.tone === "err" ? "is-err" : ""}`} />
          <span>{info.text}</span>
          {paused ? (
            <Button size="sm" onClick={() => setPaused(false)}>
              {t("remote.resume")}
            </Button>
          ) : (
            r.enabled && (
              <Button size="sm" onClick={() => setPaused(true)}>
                {t("remote.pause")}
              </Button>
            )
          )}
        </div>

        <div className="remote-fields">
          <div className="remote-field">
            <label htmlFor="remote-pc-name">{t("remote.pcName")}</label>
            <Input
              id="remote-pc-name"
              value={pcName}
              placeholder={remote?.pcName || "My PC"}
              onChange={(e) => setPcName(e.target.value)}
              onBlur={() => {
                if (pcName.trim() !== r.pcName) saveRemote({ pcName: pcName.trim() });
              }}
            />
          </div>
          <div className="remote-field" style={{ justifyContent: "flex-end" }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10, paddingTop: 18 }}>
              <span style={{ fontSize: 12.5, color: "var(--fg-2)" }}>{t("remote.pausePublic")}</span>
              <Switch label={t("remote.pausePublic")} checked={r.blockOnPublicNetwork} onChange={(blockOnPublicNetwork) => saveRemote({ blockOnPublicNetwork })} />
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
              <span style={{ fontSize: 12.5, color: "var(--fg-2)" }}>{t("remote.viewPreviews")}</span>
              <Switch label={t("remote.viewPreviews")} checked={r.allowViewPreviews} onChange={(allowViewPreviews) => saveRemote({ allowViewPreviews })} />
            </div>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 10 }}>
              <span style={{ fontSize: 12.5, color: "var(--fg-2)" }}>{t("remote.alerts")}</span>
              <Switch label={t("remote.alerts")} checked={r.alerts} onChange={(alerts) => saveRemote({ alerts })} />
            </div>
          </div>
        </div>
        {r.alerts && <div style={{ fontSize: 12, color: "var(--fg-3)" }}>{t("remote.alertsHint")}</div>}

        <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, paddingTop: 4 }}>
          <div style={{ fontSize: 13, fontWeight: 600, color: "var(--fg)" }}>{t("remote.devices", { n: remote?.devices.length ?? 0 })}</div>
          <div style={{ display: "flex", gap: 8 }}>
            <Button size="sm" variant="primary" onClick={() => void startPair()}>
              {t("remote.pair")}
            </Button>
          </div>
        </div>

        {r.relayUrl !== OFFICIAL_RELAY && (
          <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 8, fontSize: 12.5, color: "var(--fg-2)" }}>
            <span>{t("remote.ownRelay", { host: hostOf(r.relayUrl) })}</span>
            <Button size="sm" onClick={() => requestNavigation("settings", "developer")}>{t("remote.ownRelayChange")}</Button>
          </div>
        )}

        <div className="remote-devices">
          {!remote || remote.devices.length === 0 ? (
            <div style={{ fontSize: 12.5, color: "var(--fg-3)", padding: "6px 0" }}>{t("remote.none", { host: hostOf(r.relayUrl) })}</div>
          ) : (
            remote.devices.map((d) => (
              <div key={d.id} className="remote-device">
                <div className="remote-device-meta">
                  <div className="remote-device-name">
                    <span className={`remote-dot ${d.connected ? "is-on" : ""}`} />
                    <span>{d.label}</span>
                    {r.alerts && d.push && <StatusPill tone="info" label={t("remote.getsAlerts")} />}
                  </div>
                  <div className="remote-device-sub">{d.connected ? t("remote.viewingNow") : d.pending ? t("remote.waitingFirst") : t("remote.lastSeen", { when: ago(d.lastSeenAt) })}</div>
                </div>
                <div className="remote-device-actions">
                  <Segmented
                    label={t("remote.roleFor", { name: d.label })}
                    value={d.role}
                    options={[
                      { value: "control", label: t("remote.roleControl") },
                      { value: "readonly", label: t("remote.roleView") },
                    ]}
                    onChange={(v) => void setRole(d.id, v as RemoteRole)}
                  />
                  {r.alerts && d.push && (
                    <Button size="sm" onClick={() => testAlert(d.id)}>
                      {t("remote.testAlert")}
                    </Button>
                  )}
                  <Button size="sm" variant="danger" onClick={() => void revoke(d.id, d.label)}>
                    {t("remote.revoke")}
                  </Button>
                </div>
              </div>
            ))
          )}
        </div>
      </div>

      <PairDialog open={pairOpen} session={remote?.pairing ?? null} connected={remote?.state === "connected"} onClose={() => setPairOpen(false)} />
    </SettingSection>
  );
}
