import { useEffect, useState } from "react";
import { api, events, type QaStatus } from "../../api";
import { toastError } from "../../ui/Toast";
import { t } from "../../i18n";
import { BackToStable } from "./BackToStable";
import { ProfileCode } from "./ProfileCode";
import "../vault/vault.css";

export function QaLock({ status }: { status: QaStatus }) {
  const [waiting, setWaiting] = useState(false);
  const [asking, setAsking] = useState(false);
  useEffect(() => {
    const failed = events.onQaFailed(() => setWaiting(false));
    return () => void failed.then((un) => un());
  }, []);

  const signIn = () => {
    setWaiting(true);
    api.qaSignIn().catch((e) => {
      setWaiting(false);
      toastError(e);
    });
  };

  return (
    <main className="vault-stage scroll flex-1 min-w-0">
      <div className="vault-card enter">
        <h1 className="text-lg font-semibold">{t("qa.lock.title")}</h1>
        <p className="text-fg-2">{status.user ? t("qa.lock.expired") : t("qa.lock.signedOut")}</p>
        <button type="button" className="btn btn-primary" onClick={signIn} aria-disabled={waiting || undefined} data-autofocus>
          {waiting ? t("qa.lock.waiting") : t("qa.lock.signIn")}
        </button>
        <ProfileCode />
        <button type="button" className="btn" onClick={() => setAsking(true)}>{t("qa.lock.back")}</button>
      </div>
      <BackToStable status={status} open={asking} onClose={() => setAsking(false)} />
    </main>
  );
}
