import { useState } from "react";
import { api, type AccountSummary, type Instance } from "../../api";
import { useGame, useInstances, usePlatformCaps } from "../../data";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { ConfirmDialog } from "../../ui/Dialog";
import { toastError } from "../../ui/Toast";
import { accountName, Avatar } from "../accounts/shared";
import { EndedPanel } from "../dashboard/Ended";
import { Trouble } from "../dashboard/Trouble";
import { useWindowTools } from "../dashboard/windowTools";
import { isRunning, STATES } from "../launch/Running";
import { Line } from "./parts";

function Client({ i, account: a, canShow }: { i: Instance; account: AccountSummary | undefined; canShow: boolean }) {
  const game = useGame(i.placeId).data;
  const [closing, setClosing] = useState(false);
  const [label, color] = STATES[i.state];
  const close = () => {
    setClosing(true);
    api.instanceClose(i.id, false).catch(toastError).finally(() => setClosing(false));
  };
  return (
    <li className="simple-client">
      {a && <Avatar account={a} size={40} />}
      <Line
        label={a ? accountName(a) : t("launch.accountN", { id: i.accountId })}
        hint={<><span aria-hidden="true" className="led inline-block me-1.5" style={{ color }} />{game ? `${label} · ${game.name}` : label}</>}
      >
        {canShow && <Button size="md" icon="eye" onClick={() => api.instanceShow(i.id, "focus").catch(toastError)}>{t("home.show")}</Button>}
        <Button size="md" variant="danger" busy={closing} disabled={closing} onClick={close}>{t("common.close")}</Button>
      </Line>
    </li>
  );
}

export function RunningList({ accounts, onPlay }: { accounts: AccountSummary[]; onPlay: () => void }) {
  const instances = useInstances().data ?? [];
  const list = instances.filter(isRunning);
  const byId = new Map(accounts.map((a) => [a.id, a]));
  const caps = usePlatformCaps();
  const tools = useWindowTools();
  const [asking, setAsking] = useState(false);
  const [closing, setClosing] = useState(false);
  const closeAll = () => {
    setClosing(true);
    api.instancesCloseAll().catch(toastError).finally(() => {
      setClosing(false);
      setAsking(false);
    });
  };
  return (
    <main className="scroll page simple-page">
      <div className="simple-column">
        <div className="simple-head">
          <h1 className="simple-title">{list.length ? t("home.playing", { count: list.length }) : t("home.idle")}</h1>
          <div className="flex flex-wrap gap-2">
            {list.length > 1 && caps.windowControl && <Button icon="grid" disabled={tools.busy} onClick={() => void tools.tile(false)}>{t("simple.layout")}</Button>}
            {list.length > 1 && <Button variant="danger" onClick={() => setAsking(true)}>{t("home.closeAllEllipsis")}</Button>}
            <Button variant="primary" icon="play" onClick={onPlay}>{list.length ? t("simple.playMore") : t("common.launch")}</Button>
          </div>
        </div>
        <Trouble list={instances} byId={byId} />
        {list.length > 0 && <ul className="panel simple-lines">{list.map((i) => <Client key={i.id} i={i} account={byId.get(i.accountId)} canShow={caps.windowControl} />)}</ul>}
        <EndedPanel accounts={accounts} />
      </div>
      <ConfirmDialog open={asking} onClose={() => !closing && setAsking(false)} onConfirm={closeAll} busy={closing} title={t("home.sel.closeTitle", { count: list.length })} text={t("launch.running.closeAllText", { count: list.length })} confirmLabel={t("home.closeAllClients")} />
    </main>
  );
}
