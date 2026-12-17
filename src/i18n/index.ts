import { Fragment, createElement, useEffect, useReducer, type ReactNode } from "react";
import { getCachedCaps } from "../app/platform";
import { readStored, writeStored } from "../ui/stored";
import type en from "./locales/en.json";

export const LANGUAGES = [
  ["en", "English"],
  ["ar", "العربية"],
  ["bs", "Bosanski"],
  ["de", "Deutsch"],
  ["es", "Español"],
  ["fil", "Filipino"],
  ["fr", "Français"],
  ["id", "Bahasa Indonesia"],
  ["ja", "日本語"],
  ["ko", "한국어"],
  ["pl", "Polski"],
  ["pt", "Português (Brasil)"],
  ["ru", "Русский"],
  ["sv", "Svenska"],
  ["th", "ไทย"],
  ["tr", "Türkçe"],
  ["vi", "Tiếng Việt"],
  ["zh", "简体中文"],
] as const;
export type Lang = (typeof LANGUAGES)[number][0];

type Catalog = Record<string, string>;
const loaders = import.meta.glob<Catalog>("./locales/*.json", { import: "default" });
const catalogs: Partial<Record<Lang, Catalog>> = {};
const LANG_KEY = "roalt.lang";

type PluralSuffix = "_one" | "_few" | "_many" | "_other";
type Base<K> = K extends `${infer B}${PluralSuffix}` ? B : K;
export type Key = Base<keyof typeof en>;
type Params = Record<string, string | number>;

let lang: Lang = "en";
let rules = new Intl.PluralRules("en");
let numbers = new Intl.NumberFormat("en");

const isLang = (l: string): l is Lang => LANGUAGES.some(([code]) => code === l);

function resolveLang(pref: string | undefined): Lang {
  if (pref && isLang(pref)) return pref;
  for (const tag of navigator.languages ?? [navigator.language]) {
    const base = tag.toLowerCase().split("-")[0];
    if (isLang(base)) return base;
  }
  return "en";
}

function apply(next: Lang) {
  if (next === lang) return;
  lang = next;
  rules = new Intl.PluralRules(lang);
  numbers = new Intl.NumberFormat(lang);
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
  writeStored(LANG_KEY, lang);
}

const inFlight: Partial<Record<Lang, Promise<boolean>>> = {};

function load(next: Lang): Promise<boolean> {
  if (catalogs[next]) return Promise.resolve(true);
  return (inFlight[next] ??= loaders[`./locales/${next}.json`]()
    .then((cat) => {
      catalogs[next] = cat;
      return true;
    })
    .catch((e) => {
      delete inFlight[next];
      console.error(`language ${next} failed to load: ${e}`);
      return false;
    }));
}

const lastLang = resolveLang(readStored(LANG_KEY) ?? undefined);
const enLoaded = load("en");
const lastLangLoaded = lastLang === "en" ? enLoaded : load(lastLang);

export async function loadLastLang() {
  const [, ok] = await Promise.all([enLoaded, lastLangLoaded]);
  if (ok) apply(lastLang);
}

export function useLang(pref: string | undefined) {
  const [, loaded] = useReducer((n: number) => n + 1, 0);
  const next = pref === undefined ? null : resolveLang(pref);
  if (next && catalogs[next]) apply(next);
  useEffect(() => {
    if (next && !catalogs[next]) void load(next).then((ok) => ok && loaded());
  }, [next]);
}

export const getLang = () => lang;
export const isRtl = () => lang === "ar";

const NAMES_ON = {
  windows: [],
  macos: [["Windows Hello", "Touch ID"], ["Windows", "macOS"], ["RoALT.exe", "RoALT"], ["WebView2", "WebKit"], ["Task Manager", "Activity Monitor"], ["Explorer", "Finder"]],
  linux: [["Windows", "Linux"], ["RoALT.exe", "RoALT"], ["WebView2", "WebKitGTK"], ["Task Manager", "System Monitor"], ["Explorer", "Files"]],
} as const;

const onThisSystem = (text: string) => NAMES_ON[getCachedCaps().os].reduce((s: string, [from, to]) => s.replaceAll(from, to), text);

function lookup(key: Key, p?: Params): string {
  return onThisSystem(find(key, p));
}

function find(key: Key, p?: Params): string {
  const cat = catalogs[lang] ?? catalogs.en;
  const plural = typeof p?.count === "number" ? `${key}_${rules.select(p.count)}` : null;
  return (plural && (cat?.[plural] ?? cat?.[`${key}_other`])) ?? cat?.[key] ?? catalogs.en?.[key] ?? catalogs.en?.[`${key}_other`] ?? key;
}

const show = (name: string, v: string | number) => (name === "count" && typeof v === "number" ? numbers.format(v) : String(v));

export function t(key: Key, p?: Params): string {
  return lookup(key, p).replace(/\{(\w+)\}/g, (m, n: string) => (p && n in p ? show(n, p[n]) : m));
}

export function tx(key: Key, p: Record<string, ReactNode | string | number> = {}, tags: Record<string, (s: string) => ReactNode> = {}): ReactNode {
  const text = lookup(key, p as Params);
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(/<(\w+)>(.*?)<\/\1>|\{(\w+)\}/g)) {
    out.push(text.slice(last, m.index));
    if (m[1]) out.push(tags[m[1]] ? tags[m[1]](m[2]) : m[2]);
    else {
      const v = p[m[3]];
      out.push(v === undefined ? m[0] : typeof v === "number" ? show(m[3], v) : v);
    }
    last = m.index + m[0].length;
  }
  out.push(text.slice(last));
  return createElement(Fragment, null, ...out);
}

// Cached: toLocaleString builds a new formatter per call when given options, and Num formats every frame.
const formats = new Map<string, Intl.NumberFormat>();
export const fmtNum = (n: number, o?: Intl.NumberFormatOptions) => {
  if (!o) return numbers.format(n);
  const key = lang + JSON.stringify(o);
  let f = formats.get(key);
  if (!f) formats.set(key, (f = new Intl.NumberFormat(lang, o)));
  return f.format(n);
};
export const fmtSize = (bytes: number) => t("mods.size", { mb: fmtNum(Math.max(0.1, bytes / 1_048_576), { maximumFractionDigits: bytes < 10_485_760 ? 1 : 0 }) });
const dateFormats = new Map<string, Intl.DateTimeFormat>();
const DATE_PICKS: readonly (keyof Intl.DateTimeFormatOptions)[] = ["weekday", "year", "month", "day", "dayPeriod", "hour", "minute", "second", "fractionalSecondDigits", "dateStyle", "timeStyle"];
export const fmtDate = (d: Date | number, o?: Intl.DateTimeFormatOptions) => {
  const date = new Date(d);
  if (!o || Number.isNaN(date.getTime()) || !DATE_PICKS.some((k) => o[k] !== undefined)) return date.toLocaleString(lang, o);
  const key = lang + JSON.stringify(o);
  let f = dateFormats.get(key);
  if (!f) dateFormats.set(key, (f = new Intl.DateTimeFormat(lang, o)));
  return f.format(date);
};
export const fmtClock = (d: Date | number) => fmtDate(d, { hour: "2-digit", minute: "2-digit" });
export const fmtList = (items: string[], type: Intl.ListFormatType = "conjunction") => new Intl.ListFormat(lang, { type }).format(items);
