import { useId, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type McpAccess } from "../../../api";
import { t } from "../../../i18n";
import { Button } from "../../../ui/Button";
import { Segmented } from "../../../ui/controls";
import { ConfirmDialog } from "../../../ui/Dialog";
import { Input } from "../../../ui/Field";
import { StatusPill } from "../../../ui/Status";
import { copyText } from "../../../ui/Toast";
import { useRow } from "../kit/rowError";
import { SettingRow } from "../kit/SettingRow";

export const OFFICIAL_RELAY = "wss://remote.roalt.dev/ws/remote";

export function hostOf(url: string) {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}
const API_PORTAL = "https://api.roalt.dev/portal/";
const API_DOCS = "https://api.roalt.dev/docs/";

const LEVELS: readonly McpAccess[] = ["off", "read", "manage", "play"];

function AccessControl() {
  const row = useRow();
  const [asking, setAsking] = useState(false);
  const set = (mcpAccess: McpAccess) => {
    row.setResult(null);
    row.write({ mcpAccess }).catch(row.fail);
  };
  return (
    <>
      <Segmented
        label={t("settings.mcp")}
        value={row.ctx.s.mcpAccess}
        options={LEVELS.map((value) => ({ value, label: t(`settings.mcpLevel.${value}`) }))}
        onChange={(v) => (v === "play" ? setAsking(true) : set(v))}
      />
      <ConfirmDialog
        open={asking}
        onClose={() => setAsking(false)}
        onConfirm={() => {
          setAsking(false);
          set("play");
        }}
        title={t("settings.mcpPlayTitle")}
        text={t("settings.mcpPlayText")}
        confirmLabel={t("settings.mcpPlayConfirm")}
      />
    </>
  );
}

function Setup() {
  const exe = useQuery({ queryKey: ["mcpExe"], queryFn: api.mcpExe, staleTime: Infinity });
  if (!exe.data) return null;
  const json = JSON.stringify({ mcpServers: { roalt: { command: exe.data, args: ["--mcp"] } } }, null, 2);
  const cli = `claude mcp add roalt -- "${exe.data}" --mcp`;
  return (
    <div className="mt-3 flex flex-wrap gap-2">
      <Button size="sm" icon="copy" onClick={() => void copyText(json, t("settings.mcpCopied"))}>{t("settings.mcpCopyJson")}</Button>
      <Button size="sm" icon="copy" onClick={() => void copyText(cli, t("settings.mcpCopied"))}>{t("settings.mcpCopyCli")}</Button>
    </div>
  );
}

function SetupWhenOn() {
  const row = useRow();
  return row.ctx.s.mcpAccess === "off" ? null : <Setup />;
}

export function McpRow() {
  return (
    <SettingRow id="mcp" below={<SetupWhenOn />}>
      <AccessControl />
    </SettingRow>
  );
}

function ApiLinks() {
  const row = useRow();
  return (
    <div className="flex flex-wrap gap-2">
      <Button size="md" iconEnd="external" aria-describedby={row.describedBy} onClick={() => openUrl(API_PORTAL).catch(row.fail)}>{t("settings.devApiPortal")}</Button>
      <Button size="md" iconEnd="external" onClick={() => openUrl(API_DOCS).catch(row.fail)}>{t("settings.devApiDocs")}</Button>
    </div>
  );
}

export function DevApiRow() {
  return (
    <SettingRow id="devApi">
      <ApiLinks />
    </SettingRow>
  );
}

function RelayEditor() {
  const row = useRow();
  const id = useId();
  const current = row.ctx.s.remote.relayUrl;
  const [draft, setDraft] = useState(current);
  const [asking, setAsking] = useState<string | null>(null);
  const [seen, setSeen] = useState(current);
  if (current !== seen) {
    setSeen(current);
    setDraft(current);
  }
  const save = (relayUrl: string) => {
    row.setResult(null);
    row.write({ remote: { ...row.ctx.s.remote, relayUrl } }).catch(row.fail);
  };
  return (
    <div className="mt-3 flex flex-col gap-2">
      <label htmlFor={id} className="sr-only">{t("remote.relayLabel")}</label>
      <div className="flex gap-2">
        <Input id={id} mono value={draft} spellCheck={false} onChange={(e) => setDraft(e.target.value)} />
        <Button size="sm" onClick={() => setAsking(draft.trim())} disabled={draft.trim() === current}>{t("common.save")}</Button>
      </div>
      {current !== OFFICIAL_RELAY && (
        <div>
          <Button size="sm" onClick={() => save("")}>{t("settings.relayOfficial")}</Button>
        </div>
      )}
      <ConfirmDialog
        open={asking !== null}
        onClose={() => setAsking(null)}
        onConfirm={() => {
          save(asking ?? "");
          setAsking(null);
        }}
        title={t("remote.relayConfirmTitle")}
        text={t("remote.relayConfirmText", { url: asking || OFFICIAL_RELAY })}
        confirmLabel={t("remote.relayConfirm")}
      />
    </div>
  );
}

export function RelayRow() {
  return (
    <SettingRow id="relay" below={<RelayEditor />}>
      <RelayState />
    </SettingRow>
  );
}

function RelayState() {
  const row = useRow();
  const url = row.ctx.s.remote.relayUrl;
  return url === OFFICIAL_RELAY ? <StatusPill tone="neutral" label={t("settings.relayIsOfficial")} /> : <StatusPill tone="attention" label={t("settings.relayIsCustom")} />;
}
