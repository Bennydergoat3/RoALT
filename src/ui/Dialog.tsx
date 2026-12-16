import { useCallback, useEffect, useId, useReducer, useRef, type DialogHTMLAttributes, type ReactNode, type RefObject } from "react";
import { AnimatePresence, motion } from "motion/react";
import { IconButton } from "./Button";
import { isRtl, t } from "../i18n";
import { DUR, Morph, SPRING, Swap, TWEEN, useReducedMotionFlag } from "./motion";

const FADE_MS = DUR.dialogExit + 90;

export function useModal(open: boolean, onClose: () => void, opened: (d: HTMLDialogElement) => void): DialogHTMLAttributes<HTMLDialogElement> & { ref: RefObject<HTMLDialogElement | null> } {
  const ref = useRef<HTMLDialogElement>(null);
  const downOnBackdrop = useRef(false);
  const openedAt = useRef(0);
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) {
      d.showModal();
      openedAt.current = Date.now();
      opened(d);
    }
    if (!open && d.open) d.close();
  }, [open]);
  return {
    ref,
    // React passes a nested dialog's cancel and close up the tree: only this one's own count.
    onCancel: (e) => {
      if (e.target !== e.currentTarget) return;
      e.preventDefault();
      onClose();
    },
    onPointerDown: (e) => (downOnBackdrop.current = e.target === e.currentTarget),
    // A press on the backdrop let go inside is no click on the backdrop.
    onPointerUp: (e) => (downOnBackdrop.current &&= e.target === e.currentTarget),
    onClick: (e) => {
      if (downOnBackdrop.current && e.target === e.currentTarget && Date.now() - openedAt.current > 400) onClose();
    },
    // A second Esc closes a dialog natively, past onCancel: reopen it and ask the owner.
    onClose: (e) => {
      if (e.target !== e.currentTarget) return;
      if (open && !e.currentTarget.open) {
        e.currentTarget.showModal();
        onClose();
      }
    },
  };
}

export function Dialog({ open, onClose, title, width = 440, describedBy, children }: {
  open: boolean;
  onClose: () => void;
  title: string;
  width?: number;
  describedBy?: string;
  children: ReactNode;
}) {
  const titleId = useId();
  const kept = useRef<{ title: string; children: ReactNode } | null>(null);
  const [, letGo] = useReducer((n: number) => n + 1, 0);
  if (open) kept.current = { title, children };
  useEffect(() => {
    if (open) return;
    const timer = setTimeout(() => {
      kept.current = null;
      letGo();
    }, FADE_MS);
    return () => clearTimeout(timer);
  }, [open]);
  const shown = kept.current ?? { title, children: null };
  const opens = useRef(0);
  const wasOpen = useRef(open);
  if (open && !wasOpen.current) opens.current++;
  wasOpen.current = open;

  const modal = useModal(open, onClose, (d) => {
    // showModal would focus the header's close button; prefer the marked or first field.
    const first = d.querySelector<HTMLElement>("[data-autofocus]") ?? d.querySelector<HTMLElement>("input:not([disabled]):not([type=checkbox]):not([type=radio]), textarea");
    first?.focus();
  });

  return (
    <dialog
      {...modal}
      className="dlg"
      style={{ width }}
      aria-labelledby={titleId}
      aria-describedby={describedBy}
      data-tauri-drag-region="false"
      // Esc is handled here: a second Esc skips `cancel` and the browser would force-close the dialog.
      onKeyDown={(e) => {
        if (e.key !== "Escape" || e.defaultPrevented) return;
        const d = e.currentTarget;
        if ((e.target as Element).closest("dialog") !== d || d.querySelector("[popover]:popover-open:not([data-passive])")) return;
        e.preventDefault();
        onClose();
      }}
    >
      <div className="dlg-head">
        <h2 id={titleId} className="dlg-title relative">
          <Swap key={opens.current} k={shown.title}>{shown.title}</Swap>
        </h2>
        <IconButton icon="x" label={t("common.close")} onClick={onClose} />
      </div>
      {shown.children}
    </dialog>
  );
}

export function DialogSteps({ step, direction = 1, children }: { step: string | number; direction?: 1 | -1; children: ReactNode }) {
  const reduced = useReducedMotionFlag();
  const changing = useRef(false);
  const focusNewStep = useCallback((el: HTMLDivElement | null) => {
    if (!el) return;
    if (changing.current) el.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    changing.current = true;
  }, []);
  const x = reduced ? 0 : 18 * direction * (isRtl() ? -1 : 1);
  return (
    <Morph axis="height" transition={SPRING.size}>
      <div style={{ position: "relative", overflowX: "clip" }}>
        <AnimatePresence mode="wait" initial={false}>
          <motion.div
            key={step}
            ref={focusNewStep}
            initial={{ opacity: 0, x }}
            animate={{ opacity: 1, x: 0, transition: SPRING.gentle }}
            exit={{ opacity: 0, x: -x, transition: TWEEN.exit }}
          >
            {children}
          </motion.div>
        </AnimatePresence>
      </div>
    </Morph>
  );
}

export function ConfirmDialog({ open, onClose, onConfirm, title, text, confirmLabel, busy, safe }: {
  open: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  text: ReactNode;
  confirmLabel: string;
  busy?: boolean;
  safe?: boolean;
}) {
  const textId = useId();
  return (
    <Dialog open={open} onClose={onClose} title={title} width={420} describedBy={textId}>
      <div id={textId} className="dlg-body text-fg-2">{text}</div>
      <div className="dlg-foot">
        <button type="button" className="btn" onClick={onClose} data-autofocus>{t("common.cancel")}</button>
        {/* Not `disabled` while busy: that would drop the focus of whoever pressed it. */}
        <button type="button" className={`btn ${safe ? "btn-primary" : "btn-danger"}`} onClick={() => !busy && onConfirm()} aria-disabled={busy || undefined}>
          {confirmLabel}
        </button>
      </div>
    </Dialog>
  );
}
