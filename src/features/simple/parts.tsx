import type { ReactNode } from "react";
import type { AccountSummary } from "../../api";
import { Icon } from "../../ui/Icon";
import { Avatar } from "../accounts/shared";

const FACES = 5;

export function Faces({ list }: { list: AccountSummary[] }) {
  return (
    <span className="simple-faces" aria-hidden="true">
      {list.slice(0, FACES).map((a) => <Avatar key={a.id} account={a} size={28} />)}
      {list.length > FACES && <span className="simple-more">+{list.length - FACES}</span>}
    </span>
  );
}

export function GameArt({ url, size }: { url: string | null | undefined; size?: number }) {
  return url ? (
    <img src={url} alt="" className="simple-art" style={{ width: size }} loading="lazy" />
  ) : (
    <span className="simple-art" aria-hidden="true" style={{ width: size }}><Icon name="play" size={20} /></span>
  );
}

export function Line({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children?: ReactNode }) {
  return (
    <div className="simple-line">
      <span className="simple-text">
        <span className="font-medium">{label}</span>
        {hint && <span className="simple-dim">{hint}</span>}
      </span>
      {children}
    </div>
  );
}

export function Choice({ on, lead, title, text, onPick }: { on: boolean; lead: ReactNode; title: string; text: ReactNode; onPick: () => void }) {
  return (
    <button type="button" className="simple-line simple-choice" aria-pressed={on} onClick={onPick}>
      {lead}
      <span className="simple-text">
        <span className="font-medium">{title}</span>
        <span className="simple-dim">{text}</span>
      </span>
      {on && <Icon name="check" size={18} />}
    </button>
  );
}
