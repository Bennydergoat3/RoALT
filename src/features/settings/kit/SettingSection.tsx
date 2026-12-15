import { useId, type ReactNode } from "react";
import { t, type Key } from "../../../i18n";
import { Collapse } from "../../../ui/motion";
import { entry, shown } from "../registry";
import { EntryRow, Scoped, useScopeCtx } from "./SettingRow";

type SectionProps = {
  label?: Key;
  ids?: readonly string[];
  sub?: boolean;
  block?: string;
  children?: ReactNode;
};

export function SettingSection(props: SectionProps) {
  return (
    <Scoped>
      <Section {...props} />
    </Scoped>
  );
}

function Section({ label, ids = [], sub, block, children }: SectionProps) {
  const ctx = useScopeCtx();
  const heading = useId();
  const Heading = sub ? "h3" : "h2";
  if (!children && ids.length > 0 && ids.every((id) => !shown(entry(id), ctx))) return null;
  return (
    <section className="set-section" aria-labelledby={label && heading} data-block={block}>
      {label && <Heading id={heading} className="section-title set-heading">{t(label)}</Heading>}
      <div className="panel set-group">
        {ids.map((id) => {
          const when = entry(id).when;
          return when ? (
            <Collapse key={id} open={when(ctx)} className="set-wrap">
              <EntryRow id={id} />
            </Collapse>
          ) : (
            <EntryRow key={id} id={id} />
          );
        })}
        {children}
      </div>
    </section>
  );
}
