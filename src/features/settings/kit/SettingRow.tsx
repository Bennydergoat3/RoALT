import "../settings.css";
import { createContext, memo, useCallback, useContext, useId, useMemo, useRef, useState, type ComponentType, type ReactNode } from "react";
import { motion } from "motion/react";
import { useQueryClient } from "@tanstack/react-query";
import type { Settings, SettingsPatch } from "../../../api";
import { qk, useBackgroundUrl, useGpuAdapters, usePlatformCaps, useQaStatus, useSetSettings, useSettings, useVault } from "../../../data";
import { t } from "../../../i18n";
import { Icon } from "../../../ui/Icon";
import { Collapse, SPRING } from "../../../ui/motion";
import { useJumpTarget } from "../jump";
import { childrenOf, dyn, entry, paragraphs, shown, type Ctx } from "../registry";
import { RISK_LABELS_ON } from "../risk";
import { AutoControl } from "./AutoControl";
import { errorText, RowContext, type RowApi } from "./rowError";
import { RiskTag } from "./RiskTag";

export type RowRenderers = Readonly<Record<string, ComponentType>>;
export const Renderers = createContext<RowRenderers>({});

export const SearchHits = createContext<ReadonlySet<string> | null>(null);

export function useCtx(): Ctx {
  const s = useSettings().data!;
  const vault = useVault().data!;
  const background = !!useBackgroundUrl();
  const gpus = !!useGpuAdapters().data?.length;
  const caps = usePlatformCaps();
  const qa = !!useQaStatus().data?.visible;
  return useMemo(() => ({ s, vault, background, gpus, caps, qa }), [s, vault, background, gpus, caps, qa]);
}

type Shared = { ctx: Ctx; save: (patch: SettingsPatch) => Promise<Settings> };
const SharedRows = createContext<Shared | null>(null);

export function RowsScope({ children }: { children: ReactNode }) {
  const ctx = useCtx();
  const save = useSetSettings({ quiet: true }).mutateAsync;
  const shared = useMemo(() => ({ ctx, save }), [ctx, save]);
  return <SharedRows value={shared}>{children}</SharedRows>;
}

const useShared = () => useContext(SharedRows)!;

export const useScopeCtx = () => useShared().ctx;

export function Scoped({ children }: { children: ReactNode }) {
  return useContext(SharedRows) ? children : <RowsScope>{children}</RowsScope>;
}

export const EntryRow = memo(function EntryRow({ id }: { id: string }) {
  const Draw = useContext(Renderers)[id];
  return Draw ? <Draw /> : <SettingRow id={id} />;
});

type RowProps = {
  id: string;
  name?: string;
  children?: ReactNode;
  title?: ReactNode;
  status?: ReactNode;
  detail?: ReactNode;
  more?: ReactNode;
  below?: ReactNode;
};

export function SettingRow(props: RowProps) {
  return useContext(SharedRows) ? <Row {...props} /> : <RowsScope><Row {...props} /></RowsScope>;
}

const Row = memo(function Row({ id, name, children, title, status, detail, more, below }: RowProps) {
  const e = entry(id);
  const { ctx, save } = useShared();
  const qc = useQueryClient();
  const ref = useRef<HTMLDivElement>(null);
  const uid = useId();
  const hits = useContext(SearchHits);
  const found = !!hits?.has(id);
  const [open, setOpen] = useState(found);
  const [wasFound, setWasFound] = useState(found);
  if (found !== wasFound) {
    setWasFound(found);
    if (found) setOpen(true);
  }
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<string | null>(null);
  useJumpTarget(id, ref, !hits);

  const label = t(e.label);
  const about = t("settings.moreAbout", { label: name ?? label });
  const hint = e.hint && dyn(e.hint, ctx);
  const body = more ?? paragraphs(e, ctx).map((p) => <p key={p}>{p}</p>);
  const hasMore = more !== undefined || !!e.more;
  const ids = useMemo(() => ({ hint: `${uid}-hint`, more: `${uid}-more`, error: `${uid}-error` }), [uid]);
  const kids = childrenOf(id);
  const subs = kids.filter((k) => shown(k, ctx));
  const toggle = useCallback(() => setOpen((o) => !o), []);

  const row: RowApi = useMemo(
    () => ({
      entry: e,
      ctx,
      describedBy: [hint && ids.hint, error && ids.error].filter(Boolean).join(" ") || undefined,
      write: (patch) => {
        setError(null);
        return save(patch).then(
          (s) => {
            for (const k of e.invalidates ?? []) qc.invalidateQueries({ queryKey: qk[k] });
            return s;
          },
          (err) => void setError(errorText(err)),
        );
      },
      fail: (err) => setError(errorText(err)),
      setError,
      setResult,
      refocus: (selector = "button") =>
        requestAnimationFrame(() => {
          const el = ref.current;
          const at = document.activeElement;
          if (el && (!at || at === document.body || at.matches("main") || el.contains(at))) el.querySelector<HTMLElement>(`.set-control ${selector}`)?.focus();
        }),
    }),
    [e, ctx, hint, error, ids, save, qc],
  );

  const moreButton = hasMore && (
    <button
      type="button"
      className="set-more-btn"
      aria-expanded={open}
      aria-controls={open ? ids.more : undefined}
      aria-label={about}
      data-tip={about}
      onClick={toggle}
    >
      <motion.span className="grid" initial={false} animate={{ rotate: open ? 180 : 0 }} transition={SPRING.snappy}>
        <Icon name="chevron" size={14} />
      </motion.span>
    </button>
  );

  return (
    <RowContext value={row}>
      <div ref={ref} id={`set-${id}`} data-setting className="set-row" role="group" aria-label={name ?? label}>
        <div className="set-line">
          <div className="set-text">
            <div className="set-title">
              {title ?? <span className="set-label">{label}</span>}
              {status ?? (RISK_LABELS_ON && e.risk && <RiskTag k={e.risk} />)}
              {!hint && moreButton}
            </div>
            {hint && (
              <p className="set-hint">
                <span id={ids.hint} data-more={hasMore || undefined} onClick={hasMore ? toggle : undefined}>{hint}</span>
                {moreButton}
              </p>
            )}
            {detail && <div className="set-detail">{detail}</div>}
          </div>
          <div className="set-control">{children ?? <AutoControl />}</div>
        </div>
        {hasMore && (
          <Collapse open={open}>
            <div id={ids.more} className="set-more">{body}</div>
          </Collapse>
        )}
        {kids.length > 0 && (
          <Collapse open={subs.length > 0}>
            <div className="set-subs-pad">
              <div className="set-subs">
                {subs.map((k) => (
                  <EntryRow key={k.id} id={k.id} />
                ))}
              </div>
            </div>
          </Collapse>
        )}
        {below}
        <div role="status">
          <Collapse open={!!result}>
            <p className="set-result">{result}</p>
          </Collapse>
        </div>
        <Collapse open={!!error}>
          <p id={ids.error} role="alert" className="alert set-error">{error}</p>
        </Collapse>
      </div>
    </RowContext>
  );
});
