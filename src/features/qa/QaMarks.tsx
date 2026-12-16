import { openUrl } from "@tauri-apps/plugin-opener";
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
