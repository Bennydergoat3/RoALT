import { useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { Settings } from "../api";
import { useBackgroundStill, useBackgroundUrl } from "../data";
import { prefersReducedMotion, useMotionOff } from "../ui/motion";
import { viewTransitionsDisabled } from "./platform";
import { writeStored } from "../ui/stored";
import { accentTokens, GROUNDS, lookCss, lookTokens, type Grounds } from "./look";

export { accentTokens, contrast, GROUNDS } from "./look";

export const THEME_KEY = "roalt.theme";
export const ACCENT_KEY = "roalt.accent";
export const LOOK_KEY = "roalt.look";
export const ROUND_KEY = "roalt.round";

const SEE_THROUGH: Record<string, number> = { "--ground": 50, "--surface-1": 72, "--surface-2": 84, "--surface-3": 88, "--island": 86, "--titlebar": 86, "--float": 92 };

export function applyAccent(hex: string, g: Grounds) {
  const root = document.documentElement;
  const a = accentTokens(hex, g);
  root.dataset.accent = "";
  root.style.setProperty("--user-accent", a.fill);
  root.style.setProperty("--user-on-accent", a.ink);
  root.style.setProperty("--user-accent-text", a.text);
  root.style.setProperty("--user-accent-ring", a.ring);
}

// The built app's CSP carries hashes, so 'unsafe-inline' is ignored and a runtime <style> is blocked; a constructed sheet isn't.
let lookSheet: CSSStyleSheet | null = null;
let lookText: string | null = null;

export function applyLook(css: string | null) {
  const root = document.documentElement;
  if (css === null) {
    if (lookSheet) document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== lookSheet);
    delete root.dataset.look;
    return;
  }
  lookSheet ??= new CSSStyleSheet();
  if (lookText !== css) {
    lookSheet.replaceSync(css);
    lookText = css;
  }
  if (!document.adoptedStyleSheets.includes(lookSheet)) document.adoptedStyleSheets = [...document.adoptedStyleSheets, lookSheet];
  root.dataset.look = "";
}

/** The window's focus, not the page's: Browse's roblox.com pane is a webview of its own. */
export function useFocused() {
  const [focused, setFocused] = useState(() => document.hasFocus());
  useEffect(() => {
    const un = getCurrentWindow().onFocusChanged(({ payload }) => setFocused(payload));
    return () => void un.then((f) => f());
  }, []);
  return focused;
}

export function useTheme(s: Settings | undefined) {
  const [dark, setDark] = useState(() => document.documentElement.dataset.theme !== "light");
  const theme = s?.theme;
  const accent = s?.accent ?? "";
  const look = s?.look;
  const base = look?.base ?? "dark";
  const custom = useMemo(() => (theme === "custom" && look ? lookTokens(look) : null), [theme, look]);
  const css = custom && lookCss(custom.tokens);
  const fill = accent || custom?.colors.fg || "";
  const round = String((s?.corners ?? 100) / 100);
  const dim = Math.max(40, s?.backgroundDim ?? 60);
  const moving = useBackgroundUrl(!!s);
  const still = useBackgroundStill(!!s);
  const motion = s?.backgroundMotion ?? "focused";
  const focused = useFocused();
  const motionOff = useMotionOff();
  const plays = !!still && !motionOff && (motion === "always" || (motion === "focused" && focused));
  const image = still && !plays ? still : moving;
  const applied = useRef<string | null>(null);

  useEffect(() => {
    if (!theme) return;
    const root = document.documentElement;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const t = theme === "custom" ? base : theme === "system" ? (mq.matches ? "dark" : "light") : theme;
      root.dataset.theme = t;
      setDark(t !== "light");
      applyLook(css);
      const grounds = custom?.grounds ?? GROUNDS[t];
      if (fill) applyAccent(fill, grounds);
      else delete root.dataset.accent;
      root.style.setProperty("--round", round);
      for (const v of Object.keys(SEE_THROUGH)) root.style.removeProperty(v);
      if (image) {
        const style = getComputedStyle(root);
        root.style.setProperty("--bg-dim", `color-mix(in srgb, ${style.getPropertyValue("--ground").trim()} ${dim}%, transparent)`);
        for (const [v, keep] of Object.entries(SEE_THROUGH)) root.style.setProperty(v, `color-mix(in srgb, ${style.getPropertyValue(v).trim()} ${keep}%, transparent)`);
        root.style.setProperty("--bg-image", `url("${image}")`);
        root.dataset.bg = "";
      } else {
        delete root.dataset.bg;
      }
      if (image && plays) root.dataset.bgLive = "";
      else delete root.dataset.bgLive;
      writeStored(THEME_KEY, t);
      writeStored(ACCENT_KEY, fill || null);
      writeStored(LOOK_KEY, css);
      writeStored(ROUND_KEY, round === "1" ? null : round);
    };
    const key = `${theme}|${mq.matches}`;
    const switching = applied.current !== null && applied.current.split("|")[0] !== theme;
    applied.current = key;
    if (switching) crossFade(apply);
    else apply();
    if (theme !== "system") return;
    const onSystem = () => crossFade(apply);
    mq.addEventListener("change", onSystem);
    return () => mq.removeEventListener("change", onSystem);
  }, [theme, base, custom, css, fill, round, image, plays, dim]);
  return dark;
}

function crossFade(apply: () => void) {
  const root = document.documentElement;
  const settle = () => requestAnimationFrame(() => requestAnimationFrame(() => delete root.dataset.instant));
  root.dataset.instant = "";
  if (prefersReducedMotion() || viewTransitionsDisabled() || !("startViewTransition" in document)) {
    apply();
    return settle();
  }
  root.dataset.vt = "theme";
  const vt = document.startViewTransition(apply);
  vt.finished.finally(() => {
    delete root.dataset.vt;
    settle();
  });
}
