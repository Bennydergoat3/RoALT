import { useState } from "react";
import { api, type QaStatus } from "../../api";
import { t } from "../../i18n";
import { ConfirmDialog } from "../../ui/Dialog";
import { toastError } from "../../ui/Toast";

export function BackToStable({ status, open, onClose }: { status: QaStatus; open: boolean; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const back = () => {
    setBusy(true);
    api.qaBackToStable(!status.preQa).catch((e) => {
      setBusy(false);
      onClose();
      toastError(e);
    });
  };
  return (
    <ConfirmDialog
      open={open}
      onClose={onClose}
      onConfirm={back}
      busy={busy}
      safe={status.preQa}
      title={t("qa.back.title")}
      text={status.preQa ? t("qa.back.restore") : t("qa.back.noSnapshot")}
      confirmLabel={status.preQa ? t("qa.back.confirm") : t("qa.back.fresh")}
    />
  );
}
