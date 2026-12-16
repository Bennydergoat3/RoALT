import { useEffect, useRef, useState } from "react";
import type { AccountSummary, LaunchTarget } from "../../api";
import { usePlay } from "./play";
import { PlaySteps } from "./PlaySteps";
import { RunningList } from "./RunningList";
import { SimpleSettings } from "./SimpleSettings";
import "./simple.css";

export type SimpleTab = "play" | "running" | "settings";
export type SimpleAsk = { n: number; link?: LaunchTarget };

export function SimpleView({ tab, setTab, ask, accounts, picked, setPicked, onAdd, onAdvanced }: {
  tab: SimpleTab;
  setTab: (tab: SimpleTab) => void;
  ask: SimpleAsk | null;
  accounts: AccountSummary[];
  picked: number[];
  setPicked: (ids: number[]) => void;
  onAdd: () => void;
  onAdvanced: () => void;
}) {
  const play = usePlay(accounts, picked, setPicked, () => setTab("running"));
  const [text, setText] = useState("");
  const answered = useRef(0);
  useEffect(() => {
    if (!ask || answered.current === ask.n) return;
    answered.current = ask.n;
    if (ask.link) play.follow(ask.link);
    else play.setAt(1);
  }, [ask]);
  if (tab === "running") return <RunningList accounts={accounts} onPlay={() => setTab("play")} />;
  if (tab === "settings") return <SimpleSettings accounts={accounts} onAdvanced={onAdvanced} />;
  return <PlaySteps p={play} text={text} setText={setText} onAdd={onAdd} />;
}
