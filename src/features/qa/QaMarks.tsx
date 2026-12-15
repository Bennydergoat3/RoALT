import { openUrl } from "@tauri-apps/plugin-opener";
import type { QaStatus } from "../../api";
import { t } from "../../i18n";
import { toastError } from "../../ui/Toast";
import { QA_DISCORD } from "./build";
import "./qa.css";

const VERSION = import.meta.env.APP_VERSION;

export function QaStrip() {
  return (
    <div className="qa-strip" role="note">
      <span>{t("qa.strip.build", { version: VERSION })}</span>
      <span className="qa-strip-wide" aria-hidden="true">·</span>
      <span className="qa-strip-wide">{t("qa.strip.share")}</span>
      {QA_DISCORD && (
        <>
          <span aria-hidden="true">·</span>
          <button type="button" onClick={() => openUrl(QA_DISCORD).catch(toastError)}>{t("qa.strip.report")}</button>
        </>
      )}
    </div>
  );
}

const xml = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

export function watermarkText(user: QaStatus["user"], streamer: boolean) {
  const tester = user && (streamer ? `#${user.id}` : user.name);
  return ["QA", tester, VERSION].filter(Boolean).join(" · ");
}

export function QaWatermark({ user, streamer }: { user: QaStatus["user"]; streamer: boolean }) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="360" height="200"><text x="0" y="110" transform="rotate(-22 180 100)" font-family="system-ui" font-size="22" font-weight="700" fill="white">${xml(watermarkText(user, streamer))}</text></svg>`;
  return <div className="qa-mark" aria-hidden="true" style={{ backgroundImage: `url("data:image/svg+xml,${encodeURIComponent(svg)}")` }} />;
}
