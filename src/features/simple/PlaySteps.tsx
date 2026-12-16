import { useEffect, useRef, useState } from "react";
import { t } from "../../i18n";
import { Button } from "../../ui/Button";
import { Icon } from "../../ui/Icon";
import { accountName } from "../accounts/shared";
import { MultiNotice } from "../launch/MultiNotice";
import { AccountStep } from "./AccountStep";
import { BasicsDialog } from "./Basics";
import { GameStep } from "./GameStep";
import { Faces } from "./parts";
import type { Play } from "./play";
import type { Step } from "./rules";
import { ServerStep } from "./ServerStep";

const STEPS = ["app.nav.accounts", "launch.target.game", "launch.target.server"] as const;

export function PlaySteps({ p, text, setText, onAdd }: { p: Play; text: string; setText: (s: string) => void; onAdd: () => void }) {
  const [gear, setGear] = useState<{ open: boolean; only: number | null }>({ open: false, only: null });
  const body = useRef<HTMLDivElement>(null);
  const shown = useRef(p.at);
  useEffect(() => {
    if (shown.current === p.at) return;
    shown.current = p.at;
    if (p.at !== 1) body.current?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
  }, [p.at]);
  const who = p.chosen.length === 1 ? accountName(p.chosen[0]) : p.chosen.length ? t("servers.nAccounts", { count: p.chosen.length }) : t("simple.nobody");
  const last = p.at === 2;
  return (
    <main className="simple-play">
      <ol className="simple-steps">
        {STEPS.map((name, i) => (
          <li key={name}>
            <button type="button" aria-current={i === p.at ? "step" : undefined} disabled={!p.ready.slice(0, i).every(Boolean)} onClick={() => p.setAt(i as Step)}>
              <span aria-hidden="true" className={`num ${i < p.at ? "num-done" : ""}`}>{i < p.at ? <Icon name="check" size={14} /> : i + 1}</span>
              {t(name)}
            </button>
          </li>
        ))}
      </ol>
      <div ref={body} className="scroll simple-body" key={p.at}>
        <div className="simple-column">
          {p.at === 0 && <AccountStep p={p} onAdd={onAdd} onGear={(only) => setGear({ open: true, only })} />}
          {p.at === 1 && <GameStep p={p} text={text} setText={setText} />}
          {last && <ServerStep p={p} />}
        </div>
      </div>
      <footer className="simple-foot">
        <div className="simple-column">
          {last && (p.needsMulti ? <MultiNotice wanted /> : !p.missing && p.blocked && <p role="status" className="simple-dim">{p.blocked}</p>)}
          <div className="simple-bar">
            {p.at > 0 && <Button icon="back" onClick={() => p.setAt((p.at - 1) as Step)}>{t("onboarding.back")}</Button>}
            <span className="simple-who" aria-live="polite">
              <Faces list={p.chosen} />
              <span className="truncate">{who}</span>
            </span>
            <Button variant="ghost" icon="sliders" onClick={() => setGear({ open: true, only: p.chosen.length === 1 ? p.chosen[0].id : null })}>{t("app.nav.settings")}</Button>
            {last ? (
              <Button variant="primary" className="simple-go" icon="play" busy={p.step !== null} disabled={p.step !== null || !!p.missing || !!p.blocked} onClick={() => void p.start()}>
                {p.step ?? p.missing ?? t("common.launch")}
              </Button>
            ) : (
              <Button variant="primary" className="simple-go" disabled={!p.ready[p.at]} onClick={() => p.setAt((p.at + 1) as Step)}>{t("onboarding.next")}</Button>
            )}
          </div>
        </div>
      </footer>
      <BasicsDialog open={gear.open} only={gear.only} accounts={p.accounts} onClose={() => setGear((g) => ({ ...g, open: false }))} />
    </main>
  );
}
