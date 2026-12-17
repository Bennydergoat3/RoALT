import { existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { performance } from "node:perf_hooks";
import { execSync } from "node:child_process";

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};

const label = opt("--label", "snapshot");
const outPath = opt("--out", "docs/research/perf-bench.json");
const runBuild = args.includes("--build");
const compare = args.includes("--compare");

function distMetrics() {
  const dir = join("dist", "assets");
  if (!existsSync(dir)) return null;
  const files = readdirSync(dir)
    .map((name) => ({ name, bytes: statSync(join(dir, name)).size }))
    .sort((a, b) => b.bytes - a.bytes);
  const byPrefix = (prefix, ext) =>
    files.filter((f) => f.name.startsWith(prefix) && f.name.endsWith(ext)).reduce((s, f) => s + f.bytes, 0);
  const totalJs = files.filter((f) => f.name.endsWith(".js")).reduce((s, f) => s + f.bytes, 0);
  const totalCss = files.filter((f) => f.name.endsWith(".css")).reduce((s, f) => s + f.bytes, 0);
  const entryIndexJs = byPrefix("index-", ".js");
  const toastJs = byPrefix("Toast-", ".js");
  const shellJs = byPrefix("Shell-", ".js");
  const settingsJs = byPrefix("SettingsView-", ".js");
  const accountsJs = byPrefix("AccountsView-", ".js");
  const entryCss = byPrefix("index-", ".css");
  const criticalBootJs = entryIndexJs + toastJs + shellJs;
  const html = existsSync(join("dist", "index.html")) ? readFileSync(join("dist", "index.html"), "utf8") : "";
  const eagerHtmlJs = [...html.matchAll(/assets\/([^"]+\.js)/g)].reduce((s, m) => {
    const p = join(dir, m[1]);
    return s + (existsSync(p) ? statSync(p).size : 0);
  }, 0);
  return {
    totalJsBytes: totalJs,
    totalCssBytes: totalCss,
    entryIndexJsBytes: entryIndexJs,
    toastJsBytes: toastJs,
    shellJsBytes: shellJs,
    settingsJsBytes: settingsJs,
    accountsJsBytes: accountsJs,
    entryCssBytes: entryCss,
    criticalBootJsBytes: criticalBootJs,
    eagerHtmlJsBytes: eagerHtmlJs,
    chunkCount: files.length,
    topChunks: files.slice(0, 10).map((f) => ({ name: f.name, kb: Math.round((f.bytes / 1024) * 10) / 10 })),
  };
}

function sourceHotspotAudit() {
  const read = (p) => (existsSync(p) ? readFileSync(p, "utf8") : "");
  const splash = read("src/features/splash/Splash.tsx");
  const splashRs = read("src-tauri/src/splash.rs");
  const motionCss = read("src/styles/motion.css");
  const bgCss = read("src/styles/bg-image.css");
  const islandCss = read("src/styles/island.css");
  const shell = read("src/app/Shell.tsx");
  const storage = read("src-tauri/src/storage/mod.rs");
  const cargo = read("src-tauri/Cargo.toml");
  const settledMatch = /SETTLED_MS\s*=\s*(\d+)/.exec(splash);
  const growMatch = /GROW:\s*Duration\s*=\s*Duration::from_millis\((\d+)\)/.exec(splashRs);
  return {
    splashSettledMs: settledMatch ? Number(settledMatch[1]) : 0,
    splashWindowGrowMs: growMatch ? Number(growMatch[1]) : 0,
    hasViewTransitionBlur: /::view-transition.*blur\(/s.test(motionCss) || /@keyframes\s+vt-.*blur\(/s.test(motionCss),
    hasRootHasSelector: /:root.*:has\(/.test(bgCss),
    hasSvgIslandGoo: /url\(#island-goo\)/.test(islandCss),
    shellKeepAliveActivity: /<Activity\b/.test(shell) && !/function drawView/.test(shell.split("ViewStage")[1] ?? ""),
    sqlcipherWalNormal: /synchronous\s*=\s*NORMAL/i.test(storage),
    sqlcipherSecureDeleteOff: /secure_delete\s*=\s*OFF/i.test(storage),
    releaseOptLevel: /\[profile\.release\][\s\S]*?opt-level\s*=\s*"?([^"\r\n]+)"?/.exec(cargo)?.[1] ?? "unknown",
  };
}

function loadStore() {
  if (!existsSync(outPath)) return { runs: [] };
  return JSON.parse(readFileSync(outPath, "utf8"));
}

if (compare) {
  const store = loadStore();
  if (store.runs.length < 2) {
    console.log("Need at least 2 recorded runs to compare.");
    process.exit(0);
  }
  const first = store.runs[0];
  const last = store.runs[store.runs.length - 1];
  const pct = (a, b) => (a && b !== undefined ? `${Math.round(((a - b) / a) * 1000) / 10}%` : "n/a");
  console.log(`Comparing "${first.label}" -> "${last.label}":`);
  console.table([
    {
      metric: "criticalBootJsBytes",
      before: first.dist?.criticalBootJsBytes,
      after: last.dist?.criticalBootJsBytes,
      reduction: pct(first.dist?.criticalBootJsBytes, last.dist?.criticalBootJsBytes),
    },
    {
      metric: "splashSettledMs",
      before: first.audit?.splashSettledMs,
      after: last.audit?.splashSettledMs,
      reduction: pct(first.audit?.splashSettledMs, last.audit?.splashSettledMs),
    },
    {
      metric: "splashWindowGrowMs",
      before: first.audit?.splashWindowGrowMs,
      after: last.audit?.splashWindowGrowMs,
      reduction: pct(first.audit?.splashWindowGrowMs, last.audit?.splashWindowGrowMs),
    },
    {
      metric: "buildMs",
      before: first.buildMs,
      after: last.buildMs,
      reduction: pct(first.buildMs, last.buildMs),
    },
  ]);
  process.exit(0);
}

let buildMs = null;
if (runBuild) {
  const t0 = performance.now();
  execSync("npm run build", { stdio: "inherit" });
  buildMs = Math.round(performance.now() - t0);
}

const entry = {
  label,
  at: new Date().toISOString(),
  buildMs,
  dist: distMetrics(),
  audit: sourceHotspotAudit(),
};

const store = loadStore();
store.runs.push(entry);
mkdirSync(dirname(outPath), { recursive: true });
writeFileSync(outPath, JSON.stringify(store, null, 2) + "\n");
console.log(JSON.stringify(entry, null, 2));
