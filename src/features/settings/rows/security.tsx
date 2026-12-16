import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { api, type SecurityEvent, type SecurityEventKind } from "../../../api";
import { qk, useAccounts, useMacPermissions, useNetwork, useSecurityEvents } from "../../../data";
import { fmtDate, t } from "../../../i18n";
import { Skeleton } from "../../../ui/Bits";
import { Button } from "../../../ui/Button";
import { Segmented, Switch } from "../../../ui/controls";
import { ConfirmDialog, Dialog } from "../../../ui/Dialog";
import { Swap } from "../../../ui/motion";
import { StatusDot, StatusPill, type Tone } from "../../../ui/Status";
import { toast } from "../../../ui/Toast";
import { accountName, ago } from "../../accounts/shared";
import { PasswordDialog } from "../../vault/PasswordDialog";
import { VaultFlowDialog, type VaultFlow } from "../../vault/VaultFlowDialog";
import { useRow } from "../kit/rowError";
import { SettingRow } from "../kit/SettingRow";

function DisablePasswordDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const qc = useQueryClient();
  return (
    <PasswordDialog
      open={open}
      onClose={onClose}
      title={t("settings.removeMasterTitle")}
      text={t("settings.removeMasterText")}
      submitLabel={t("settings.removeMasterSubmit")}
      current
      onSubmit={async ({ current }) => {
        await api.vaultSetMode("dpapi", current);
        toast(t("settings.removeMasterDone"));
        void qc.invalidateQueries({ queryKey: qk.vault });
      }}
    />
  );
}

function EncryptionControl() {
  const row = useRow();
  const [flow, setFlow] = useState<VaultFlow | null>(null);
  const [removing, setRemoving] = useState(false);
  return (
    <>
      <Segmented
        label={t("settings.encryption")}
        value={row.ctx.vault.mode}
        options={[
          ...(row.ctx.caps.osKeyring || row.ctx.vault.mode === "dpapi"
            ? [
                {
                  value: "dpapi" as const,
                  label: t(
                    row.ctx.caps.os === "macos"
                      ? "settings.encryptionKeychain"
                      : row.ctx.caps.os === "linux"
                        ? "settings.encryptionLinux"
                        : "settings.encryptionDpapi",
                  ),
                },
              ]
            : []),
          { value: "master" as const, label: t("settings.masterPassword") },
        ]}
        onChange={(m) => {
          if (m === "master") setFlow("setMaster");
          else setRemoving(true);
        }}
      />
      <VaultFlowDialog flow={flow} onClose={() => setFlow(null)} />
      <DisablePasswordDialog open={removing} onClose={() => setRemoving(false)} />
    </>
  );
}

export function EncryptionRow() {
  return (
    <SettingRow id="encryption">
      <EncryptionControl />
    </SettingRow>
  );
}

function ChangePassword() {
  const row = useRow();
  const [open, setOpen] = useState(false);
  const [disabling, setDisabling] = useState(false);
  const text = t("settings.changeMasterText");
  return (
    <>
      {row.ctx.caps.osKeyring && <Button size="md" onClick={() => setDisabling(true)}>{t("settings.disable")}</Button>}
      <Button size="md" aria-describedby={row.describedBy} onClick={() => setOpen(true)}>{t("settings.change")}</Button>
      <PasswordDialog
        open={open}
        onClose={() => setOpen(false)}
        title={t("settings.changeMasterTitle")}
        text={row.ctx.vault.hasRecovery ? `${text} ${t("vault.recovery.changeReminder")}` : text}
        submitLabel={t("settings.changeMasterSubmit")}
        current
        currentLabel={t("settings.currentPassword")}
        next
        onSubmit={async ({ current, next }) => {
          await api.vaultSetMode("master", current, next);
          row.setResult(t("settings.changeMasterDone"));
        }}
      />
      <DisablePasswordDialog open={disabling} onClose={() => setDisabling(false)} />
    </>
  );
}

export function MasterPasswordRow() {
  return (
    <SettingRow id="masterPassword">
      <ChangePassword />
    </SettingRow>
  );
}

function RecoveryButton() {
  const row = useRow();
  const [flow, setFlow] = useState<VaultFlow | null>(null);
  return (
    <>
      <Button size="md" aria-describedby={row.describedBy} onClick={() => setFlow("recovery")}>
        {t(row.ctx.vault.hasRecovery ? "vault.recovery.replace" : "vault.recovery.create")}
      </Button>
      <VaultFlowDialog flow={flow} onClose={() => setFlow(null)} />
    </>
  );
}

export function RecoveryCodeRow() {
  return (
    <SettingRow id="recoveryCode">
      <RecoveryButton />
    </SettingRow>
  );
}

function PublicSwitch() {
  const { ctx, write, describedBy } = useRow();
  const [asking, setAsking] = useState(false);
  return (
    <>
      <Switch
        label={t("settings.public")}
        checked={ctx.s.allowPublicNetworks}
        describedBy={describedBy}
        onChange={(on) => (on ? setAsking(true) : void write({ allowPublicNetworks: false }))}
      />
      <ConfirmDialog
        open={asking}
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false);
          void write({ allowPublicNetworks: true });
        }}
        title={t("settings.publicConfirmTitle")}
        text={t("settings.publicConfirmText")}
        confirmLabel={t("settings.publicConfirm")}
      />
    </>
  );
}

function NetworkLine() {
  const network = useNetwork();
  if (network.isError) return null;
  if (!network.data) return <Skeleton width={180} height={12} className="mt-1" />;
  const on = network.data.public;
  return (
    <Swap k={on ? "public" : "private"}>
      <span className="set-net">
        <span aria-hidden="true" className="status-mark" data-shape={on ? "diamond" : "ring"} style={{ color: on ? "var(--attention)" : "var(--fg-3)" }} />
        {t(on ? "settings.publicNow" : "settings.publicNotNow")}
      </span>
    </Swap>
  );
}

export function PublicNetworkRow() {
  return (
    <SettingRow id="publicNetworks" detail={<NetworkLine />}>
      <PublicSwitch />
    </SettingRow>
  );
}

export function MacPermissionsList() {
  const qc = useQueryClient();
  const perms = useMacPermissions();
  const [busy, setBusy] = useState<"screenRecording" | "accessibility" | null>(null);
  const request = (kind: "screenRecording" | "accessibility") => {
    setBusy(kind);
    api
      .macosRequestPermission(kind)
      .then((next) => qc.setQueryData(qk.macPermissions, next))
      .finally(() => setBusy(null));
  };
  const items = [
    { kind: "screenRecording" as const, label: t("settings.macPermScreen"), granted: perms.data?.screenRecording ?? false },
    { kind: "accessibility" as const, label: t("settings.macPermAccess"), granted: perms.data?.accessibility ?? false },
  ];
  return (
    <ul className="flex flex-col gap-2 pt-2.5">
      {items.map((item) => (
        <li key={item.kind} className="set-line">
          <span className="set-text min-w-0">
            <StatusPill
              tone={item.granted ? "ok" : "attention"}
              label={item.label}
              detail={t(item.granted ? "settings.macPermGranted" : "settings.macPermNeeded")}
            />
          </span>
          <span className="set-control">
            {!item.granted && (
              <Button size="sm" busy={busy === item.kind} disabled={busy !== null} onClick={() => request(item.kind)}>
                {t("settings.macPermOpen")}
              </Button>
            )}
          </span>
        </li>
      ))}
    </ul>
  );
}

export function MacPermissionsRow() {
  return <SettingRow id="macPermissions" below={<MacPermissionsList />} />;
}

const TONE: Partial<Record<SecurityEventKind, Tone>> = {
  unlockFailed: "err",
  unlockedAfterFailures: "attention",
  cookieRevealed: "attention",
  cookieCopied: "attention",
  cookiesExported: "attention",
  backupExported: "attention",
};

function useWho() {
  const accounts = useAccounts().data ?? [];
  return (e: SecurityEvent) => {
    const a = e.accountId === null ? undefined : accounts.find((x) => x.id === e.accountId);
    return a ? accountName(a) : e.kind === "deviceApproved" || e.kind === "deviceRemoved" ? e.detail : null;
  };
}

function VaultActivityList({ events }: { events: SecurityEvent[] }) {
  const who = useWho();
  if (!events.length) return <p className="dlg-body text-fg-2">{t("news.empty")}</p>;
  return (
    <ul className="dlg-body scroll flex flex-col gap-2 max-h-[60vh]">
      {events.map((e) => {
        const what = t(`security.event.${e.kind}`);
        return (
          <li key={e.id} className="flex items-center gap-2.5 min-w-0">
            <StatusDot tone={TONE[e.kind] ?? "neutral"} label={what} />
            <span className="font-medium">{what}</span>
            {who(e) && <span className="truncate text-fg-2 selectable">{who(e)}</span>}
            <span className="meta tabular-nums ms-auto shrink-0" data-tip={fmtDate(e.at, { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" })} tabIndex={0}>
              {ago(e.at)}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

function VaultActivityButton() {
  const row = useRow();
  const [open, setOpen] = useState(false);
  const events = useSecurityEvents();
  return (
    <>
      <Button
        size="md"
        aria-describedby={row.describedBy}
        onClick={() => setOpen(true)}
      >
        {t("settings.vaultActivityShow")}
      </Button>
      <Dialog open={open} onClose={() => setOpen(false)} title={t("settings.vaultActivity")} width={520}>
        {events.data ? <VaultActivityList events={events.data} /> : <div className="dlg-body"><Skeleton width="100%" height={120} /></div>}
        <div className="dlg-foot">
          <Button onClick={() => setOpen(false)} data-autofocus>{t("common.close")}</Button>
        </div>
      </Dialog>
    </>
  );
}

function LastEvent() {
  const who = useWho();
  const last = useSecurityEvents().data?.[0];
  if (!last) return null;
  return <span>{[t("settings.vaultActivityLast", { what: t(`security.event.${last.kind}`) }), who(last), ago(last.at)].filter(Boolean).join(" · ")}</span>;
}

export function VaultActivityRow() {
  return (
    <SettingRow id="vaultActivity" detail={<LastEvent />}>
      <VaultActivityButton />
    </SettingRow>
  );
}
