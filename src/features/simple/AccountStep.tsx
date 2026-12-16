import { useState } from "react";
import { api, type AccountSummary } from "../../api";
import { useInstances, setAccounts } from "../../data";
import { t } from "../../i18n";
import { useQueryClient } from "@tanstack/react-query";
import { Button, IconButton } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { toastError } from "../../ui/Toast";
import { accountName, Avatar } from "../accounts/shared";
import { signInAgain } from "../accounts/SignInAgainDialog";
import type { Play } from "./play";
import { launchable, type Launchable } from "./rules";

const WHY: Record<Exclude<Launchable, "ok">, () => string> = {
  playing: () => t("simple.alreadyPlaying"),
  banned: () => t("simple.banned"),
  signIn: () => t("accounts.detail.signInAgain"),
  check: () => t("accounts.menu.validate"),
};

function Tile({ p, account: a, onGear }: { p: Play; account: AccountSummary; onGear: () => void }) {
  const qc = useQueryClient();
  const [checking, setChecking] = useState(false);
  const state = launchable(a, p.live);
  const on = state === "ok" && p.picked.includes(a.id);
  const check = () => {
    setChecking(true);
    api.accountsValidate([a.id]).then((list) => setAccounts(qc, () => list), toastError).finally(() => setChecking(false));
  };
  const press = () => {
    if (state === "signIn") signInAgain([a.id]);
    else if (state === "check") check();
    else p.toggle(a.id);
  };
  return (
    <li className="simple-tile" data-on={on || undefined} data-off={state !== "ok" || undefined}>
      <button type="button" className="simple-tile-main" aria-pressed={state === "ok" ? on : undefined} disabled={state === "playing" || state === "banned" || checking} onClick={press}>
        <Avatar account={a} size={56} />
        <span className="simple-tile-name">{accountName(a)}</span>
        <span className="simple-dim truncate max-w-full">{checking ? t("accounts.status.checking") : state === "ok" ? `@${a.username}` : WHY[state]()}</span>
      </button>
      {on && <span className="simple-check" aria-hidden="true"><Icon name="check" size={14} /></span>}
      <IconButton icon="settings" label={t("simple.settingsFor", { name: accountName(a) })} className="simple-gear" onClick={onGear} />
    </li>
  );
}

export function AccountStep({ p, onGear, onAdd }: { p: Play; onGear: (id: number) => void; onAdd: () => void }) {
  const loaded = useInstances().isSuccess;
  return (
    <>
      <div className="simple-head">
        <h1 className="simple-title" tabIndex={-1}>{t("simple.who")}</h1>
        {p.usable.length > 1 && <Button onClick={p.toggleAll}>{t(p.allOn ? "launch.clear" : "launch.selectAll")}</Button>}
      </div>
      <ul className="simple-tiles" aria-busy={!loaded || undefined}>
        {p.accounts.map((a) => <Tile key={a.id} p={p} account={a} onGear={() => onGear(a.id)} />)}
        <li className="flex">
          <button type="button" className="simple-add" onClick={onAdd}>
            <Icon name="plus" size={22} />
            {t("accounts.add.title")}
          </button>
        </li>
      </ul>
    </>
  );
}
