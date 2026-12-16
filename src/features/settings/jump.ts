import { useLayoutEffect, type RefObject } from "react";
import type { QaStatus, Settings, VaultStatus } from "../../api";
import { navigate } from "../../app/navigation";
import { getCachedCaps } from "../../app/platform";
import { qk, queryClient } from "../../data";
import { FOCUSABLE } from "../../ui/a11y";
import { flash } from "../../ui/flash";
import { prefersReducedMotion } from "../../ui/motion";
import { ENTRIES, entry, shown, type Ctx, type Entry } from "./registry";
import { screenOf } from "./search";

let pending: string | null = null;
const targets = new Map<string, HTMLElement>();
let drawRest: (() => void) | null = null;

function snapshot(): Ctx | null {
  const s = queryClient.getQueryData<Settings>(qk.settings);
  const vault = queryClient.getQueryData<VaultStatus>(qk.vault);
  return s && vault ? { s, vault, background: !!queryClient.getQueryData<{ url: string | null }>(qk.background)?.url, gpus: !!queryClient.getQueryData<unknown[]>(qk.gpuAdapters)?.length, caps: getCachedCaps(), qa: !!queryClient.getQueryData<QaStatus>(qk.qa)?.visible } : null;
}

export function requestJump(id: string) {
  pending = id;
  if (targets.has(id)) return void requestAnimationFrame(() => land(id));
  if (entry(id).place.view === "settings") drawRest?.();
  if (import.meta.env.DEV && !("link" in entry(id).place))
    setTimeout(() => pending === id && console.warn(`settings: the jump to "${id}" found no row within 1 s`), 1000);
}

export function useDrawRest(draw: (() => void) | null) {
  useLayoutEffect(() => {
    if (!draw) return;
    drawRest = draw;
    if (pending && !targets.has(pending) && entry(pending).place.view === "settings") draw();
    return () => void (drawRest === draw && (drawRest = null));
  }, [draw]);
}

export function useJumpTarget(id: string, ref: RefObject<HTMLElement | null>, onItsScreen = true) {
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    targets.set(id, el);
    if (pending === id) requestAnimationFrame(() => land(id));
    if (import.meta.env.DEV && onItsScreen) audit(id);
    return () => void (targets.get(id) === el && targets.delete(id));
  }, [id, ref, onItsScreen]);
}

export function jumpTo(id: string) {
  const ctx = snapshot();
  let e = entry(id);
  while (ctx && !shown(e, ctx) && (e.fallback ?? e.parent)) e = entry((e.fallback ?? e.parent)!);
  navigate({ view: e.place.view, area: e.place.view === "settings" ? e.place.area : undefined, setting: e.id });
  requestJump(e.id);
}

function land(id: string) {
  const el = targets.get(id);
  if (pending !== id || !el?.isConnected) return;
  pending = null;
  const reduced = prefersReducedMotion();
  const control = el.querySelector<HTMLElement>(`.set-control ${FOCUSABLE}`) ?? (el.matches(FOCUSABLE) ? el : el.querySelector<HTMLElement>(FOCUSABLE));
  if (!control) el.tabIndex = -1;
  (control ?? el).focus({ preventScroll: true });
  const scroller = el.closest<HTMLElement>(".scroll");
  const r = el.getBoundingClientRect();
  const v = scroller?.getBoundingClientRect();
  if (!scroller || !v || (r.top >= v.top && r.bottom <= v.bottom)) return flash(el, reduced);
  const release = reduced ? () => {} : drawForGlide(scroller, el);
  el.scrollIntoView({ block: "center", behavior: reduced ? "instant" : "smooth" });
  if (reduced) return flash(el, reduced);
  // A short scroll may not fire scrollend.
  const done = () => {
    clearTimeout(timer);
    scroller.removeEventListener("scrollend", done);
    release();
    flash(el, reduced);
  };
  const timer = setTimeout(done, 700);
  scroller.addEventListener("scrollend", done);
}

// An off-screen block (content-visibility) keeps a guessed height: drawn here so a smooth glide aims right.
export function drawForGlide(scroller: HTMLElement, target: HTMLElement) {
  const waiting = new Set(scroller.querySelectorAll<HTMLElement>(".set-area > .set-section"));
  const forced: HTMLElement[] = [];
  for (let grew = true; grew; ) {
    grew = false;
    const view = scroller.getBoundingClientRect();
    const at = target.getBoundingClientRect().top;
    const from = Math.min(view.top, at) - view.height;
    const to = Math.max(view.bottom, at + view.height) + view.height;
    for (const b of waiting) {
      const r = b.getBoundingClientRect();
      if (r.bottom < from || r.top > to) continue;
      waiting.delete(b);
      b.style.contentVisibility = "visible";
      forced.push(b);
      grew = true;
    }
  }
  return () => {
    for (const b of forced) b.style.contentVisibility = "";
  };
}

const drawn = new Set<string>();
const told = new Set<string>();
let auditTimer = 0;

function audit(id: string) {
  drawn.add(id);
  clearTimeout(auditTimer);
  auditTimer = window.setTimeout(() => {
    const screen = screenOf(entry(id).place);
    const ctx = snapshot();
    const missing = ENTRIES.filter((e: Entry) => screenOf(e.place) === screen && !("link" in e.place) && e.control.kind !== "shortcut" && !drawn.has(e.id) && !told.has(e.id) && (!ctx || shown(e, ctx)));
    for (const e of missing) told.add(e.id);
    if (missing.length) console.warn(`settings registry: nothing on ${screen} drew ${missing.map((e) => e.id).join(", ")}`);
  }, 1500);
}
