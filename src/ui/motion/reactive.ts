import { prefersReducedMotion } from "./reduced";

const INK = ".btn, .chip, .island-item, .island-child, .seg, .menu-item";
const LEAN = ".btn-primary, .btn-play";
const LEAN_X = 5;
const LEAN_Y = 3;

let installed = false;
let press: { x: number; y: number } | null = null;
let poured: { x: number; y: number } | null = null;

export function pourFromLastPress() {
  if (!press || press === poured) return;
  poured = press;
  const root = document.documentElement;
  root.style.setProperty("--vt-x", `${press.x}px`);
  root.style.setProperty("--vt-y", `${press.y}px`);
}

function local(el: HTMLElement, e: PointerEvent) {
  const r = el.getBoundingClientRect();
  const s = el.offsetWidth ? r.width / el.offsetWidth : 1;
  return { x: (e.clientX - r.left) / s, y: (e.clientY - r.top) / s, w: el.offsetWidth, h: el.offsetHeight };
}

function ink(el: HTMLElement, e: PointerEvent) {
  const p = local(el, e);
  let box = el.querySelector<HTMLElement>(":scope > .lq-ink");
  if (!box) {
    box = document.createElement("span");
    box.className = "lq-ink";
    box.setAttribute("aria-hidden", "true");
    el.append(box);
  }
  const drop = document.createElement("span");
  drop.className = "lq-ripple";
  drop.style.left = `${p.x}px`;
  drop.style.top = `${p.y}px`;
  box.append(drop);
  drop.addEventListener("animationend", () => drop.remove(), { once: true });
  setTimeout(() => drop.remove(), 900);
}

export function installReactive() {
  if (installed) return;
  installed = true;

  document.addEventListener(
    "pointerdown",
    (e) => {
      if (!(e.target instanceof Element) || e.button !== 0) return;
      press = { x: e.clientX, y: e.clientY };
      if (prefersReducedMotion()) return;
      const chip = e.target.closest<HTMLElement>(".chip");
      if (chip) {
        const p = local(chip, e);
        chip.style.setProperty("--px", `${p.x}px`);
        chip.style.setProperty("--py", `${p.y}px`);
      }
      const hit = e.target.closest<HTMLElement>(INK);
      if (hit && !hit.matches(":disabled, [aria-disabled=true]")) ink(hit, e);
    },
    true,
  );

  document.addEventListener(
    "click",
    (e) => {
      const el = e.target instanceof Element ? e.target.closest<HTMLElement>(".switch, .cb") : null;
      el?.setAttribute("data-moved", "");
    },
    true,
  );
  document.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== " " && e.key !== "Enter") return;
      const el = e.target instanceof Element ? e.target.closest<HTMLElement>(".switch, .cb") : null;
      el?.setAttribute("data-moved", "");
    },
    true,
  );

  let leaning: HTMLElement | null = null;
  let leanRect: { left: number; top: number; w: number; h: number; scale: number } | null = null;
  let cardEl: HTMLElement | null = null;
  let cardRect: { left: number; top: number; w: number; h: number; scale: number } | null = null;
  const measure = (el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    const w = el.offsetWidth || r.width || 1;
    const h = el.offsetHeight || r.height || 1;
    return { left: r.left, top: r.top, w, h, scale: el.offsetWidth ? r.width / el.offsetWidth : 1 };
  };
  const unlean = () => {
    leaning?.style.removeProperty("--lx");
    leaning?.style.removeProperty("--ly");
    leaning = null;
    leanRect = null;
  };
  const invalidateRects = () => {
    unlean();
    cardEl = null;
    cardRect = null;
  };
  window.addEventListener("resize", invalidateRects, { passive: true });
  window.addEventListener("scroll", invalidateRects, { passive: true, capture: true });
  document.addEventListener(
    "pointermove",
    (e) => {
      if (!(e.target instanceof Element) || e.pointerType !== "mouse") return;
      if (prefersReducedMotion()) {
        if (leaning) unlean();
        return;
      }
      const btn = e.target.closest<HTMLElement>(LEAN);
      if (btn !== leaning) unlean();
      if (btn && !btn.matches(":disabled, [aria-disabled=true]")) {
        if (!leanRect || leaning !== btn) leanRect = measure(btn);
        const x = (e.clientX - leanRect.left) / leanRect.scale;
        const y = (e.clientY - leanRect.top) / leanRect.scale;
        btn.style.setProperty("--lx", `${((x / leanRect.w - 0.5) * 2 * LEAN_X).toFixed(1)}px`);
        btn.style.setProperty("--ly", `${((y / leanRect.h - 0.5) * 2 * LEAN_Y).toFixed(1)}px`);
        leaning = btn;
      }
      const card = e.target.closest<HTMLElement>(".home-card");
      if (card) {
        if (card !== cardEl || !cardRect) {
          cardEl = card;
          cardRect = measure(card);
        }
        const x = (e.clientX - cardRect.left) / cardRect.scale;
        const y = (e.clientY - cardRect.top) / cardRect.scale;
        card.style.setProperty("--mx", `${x - cardRect.w / 2}px`);
        card.style.setProperty("--my", `${y - cardRect.h / 2}px`);
      } else {
        cardEl = null;
        cardRect = null;
      }
    },
    { passive: true },
  );
  document.addEventListener("pointerleave", () => {
    unlean();
    cardEl = null;
    cardRect = null;
  });
  document.addEventListener("pointerout", (e) => {
    if (leaning && !(e.relatedTarget instanceof Node && leaning.contains(e.relatedTarget))) unlean();
    if (cardEl && !(e.relatedTarget instanceof Node && cardEl.contains(e.relatedTarget))) {
      cardEl = null;
      cardRect = null;
    }
  });
}
