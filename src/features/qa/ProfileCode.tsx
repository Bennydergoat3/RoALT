import { useState, type FormEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, asError, type QaCode } from "../../api";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Dialog, DialogSteps } from "../../ui/Dialog";
import { Field, Input } from "../../ui/Field";
import { copyText, friendly, toastError } from "../../ui/Toast";

export function ProfileCode() {
  const [open, setOpen] = useState(false);
  const [opened, setOpened] = useState(0);
  const [busy, setBusy] = useState(false);
  const show = () => {
    setOpened((n) => n + 1);
    setOpen(true);
  };
  const close = () => !busy && setOpen(false);
  return (
    <>
      <Button variant="ghost" onClick={show}>{t("qa.code.use")}</Button>
      <Dialog open={open} onClose={close} title={t("qa.code.title")} width={460}>
        <Steps key={opened} busy={busy} setBusy={setBusy} onDone={() => setOpen(false)} />
      </Dialog>
    </>
  );
}

function Steps({ busy, setBusy, onDone }: { busy: boolean; setBusy: (busy: boolean) => void; onDone: () => void }) {
  const [name, setName] = useState("");
  const [started, setStarted] = useState<QaCode | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function run(step: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      await step();
    } catch (e) {
      setError(friendly(asError(e)));
    } finally {
      setBusy(false);
    }
  }
  const getCode = (e: FormEvent) => {
    e.preventDefault();
    void run(async () => setStarted(await api.qaCodeStart(name)));
  };
  const finish = () =>
    void run(async () => {
      await api.qaCodeFinish();
      onDone();
    });

  return (
    <DialogSteps step={started ? "code" : "name"}>
      {started ? (
        <>
          <div className="dlg-body flex flex-col gap-3">
            <p className="text-fg-2">{t("qa.code.steps")}</p>
            <div className="flex items-center gap-2">
              <p className="well mono px-3 py-2.5 selectable flex-1 min-w-0">{started.code}</p>
              <Button icon="copy" onClick={() => void copyText(started.code, t("qa.code.copied"))} data-autofocus>{t("common.copy")}</Button>
            </div>
            {error && <p role="alert" className="text-[13px] text-attention">{error}</p>}
          </div>
          <div className="dlg-foot">
            <Button iconEnd="external" onClick={() => openUrl(`https://www.roblox.com/users/${started.user.id}/profile`).catch(toastError)}>{t("accounts.menu.openProfile")}</Button>
            <Button variant="primary" busy={busy} onClick={finish}>{busy ? t("settings.checking") : t("qa.code.saved")}</Button>
          </div>
        </>
      ) : (
        <form onSubmit={getCode}>
          <div className="dlg-body flex flex-col gap-3">
            <p className="text-fg-2">{t("qa.code.intro")}</p>
            <Field label={t("qa.code.username")} error={error}>
              {({ id, describedBy, invalid }) => (
                <Input id={id} aria-describedby={describedBy} invalid={invalid} value={name} onChange={(e) => setName(e.target.value)} autoComplete="off" />
              )}
            </Field>
          </div>
          <div className="dlg-foot">
            <Button type="submit" variant="primary" busy={busy}>{busy ? t("settings.checking") : t("qa.code.get")}</Button>
          </div>
        </form>
      )}
    </DialogSteps>
  );
}
