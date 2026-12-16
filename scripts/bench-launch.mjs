import assert from "node:assert/strict";
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";

const MARKS = {
  preDm: "All PreDM modules completed",
  launching: "Launching experience at",
  joining: "! Joining game",
  connected: "Connection accepted from",
};

export function parseLog(text) {
  let start, browserEpoch, datacenter;
  const at = {};
  for (const line of text.split(/\r?\n/)) {
    const m = /^(\d{4}-\d\d-\d\dT[\d:.]+Z),([\d.]+),/.exec(line);
    if (!m) continue;
    const wall = Date.parse(m[1]);
    start ??= wall - Number(m[2]) * 1000;
    browserEpoch ??= /WebClickELT browserEpoch (\d+)/.exec(line)?.[1];
    datacenter ??= /DatacenterId=(\d+)/.exec(line)?.[1];
    for (const [key, text] of Object.entries(MARKS)) if (at[key] === undefined && line.includes(text)) at[key] = wall;
  }
  if (start === undefined || browserEpoch === undefined) return null;
  const click = Number(browserEpoch);
  const since = (t) => (t === undefined ? null : Math.round(t - click));
  return {
    click: new Date(click).toISOString(),
    clientStart: since(start),
    preDm: since(at.preDm),
    boot: at.preDm === undefined ? null : Math.round(at.preDm - start),
    launching: since(at.launching),
    joining: since(at.joining),
    connected: since(at.connected),
    datacenter: datacenter ? Number(datacenter) : null,
  };
}

const median = (xs) => {
  const s = xs.filter((x) => x !== null).sort((a, b) => a - b);
  return s.length ? s[Math.floor((s.length - 1) / 2)] : null;
};

function selfTest() {
  const log = [
    "2026-12-15T14:29:35.203Z,0.203339,227c,6,Warning [FLog::Output] WebClickELT browserEpoch 1797344974013",
    "2026-12-15T14:29:35.446Z,0.446475,39b4,6,Warning [FLog::RobloxStarter] All PreDM modules completed",
    "2026-12-15T14:29:37.745Z,2.745608,502c,6 [FLog::Output] ! Joining game 'x' place 1 at 10.0.0.1",
    "2026-12-15T14:29:37.749Z,2.749587,4634,6,Info [DFLog::NetworkClient] Transport selection: canUseRbxTransport=true, DatacenterId=25960",
    "2026-12-15T14:29:37.934Z,2.934210,4634,6,Info [DFLog::NetworkClient] Connection accepted from 1.2.3.4|49600",
  ].join("\n");
  const r = parseLog(log);
  assert.equal(r.clientStart, Math.round(Date.parse("2026-12-15T14:29:35.203Z") - 203.339 - 1797344974013));
  assert.equal(r.connected, Date.parse("2026-12-15T14:29:37.934Z") - 1797344974013);
  assert.equal(r.boot, Math.round(203.339 + 243));
  assert.equal(r.launching, null);
  assert.equal(r.datacenter, 25960);
  assert.equal(parseLog("no timestamps here"), null);
  assert.equal(median([3, null, 1, 2]), 2);
  console.log("bench-launch self-test passed.");
}

function usage() {
  console.log(`Usage: node scripts/bench-launch.mjs --label <name> [--minutes 60] [--out docs/research/launcher-bench.jsonl]
       node scripts/bench-launch.mjs --report [--out ...]
       node scripts/bench-launch.mjs --self-test
Reads browser launches (logs with WebClickELT) from %LOCALAPPDATA%\\Roblox\\logs. All times are ms after the browser click.`);
  process.exit(2);
}

function report(out) {
  if (!existsSync(out)) return console.log(`No results yet in ${out}.`);
  const rows = readFileSync(out, "utf8").trim().split("\n").map((l) => JSON.parse(l));
  const labels = [...new Set(rows.map((r) => r.label))];
  const cols = ["clientStart", "boot", "preDm", "joining", "connected"];
  console.log(["label", "n", ...cols.map((c) => `${c} p50`)].join("\t"));
  for (const label of labels) {
    const of = rows.filter((r) => r.label === label);
    console.log([label, of.length, ...cols.map((c) => median(of.map((r) => r[c])) ?? "-")].join("\t"));
  }
}

const args = process.argv.slice(2);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const out = opt("--out", "docs/research/launcher-bench.jsonl");

if (args.includes("--self-test")) selfTest();
else if (args.includes("--report")) report(out);
else {
  const label = opt("--label");
  if (!label) usage();
  const after = Date.now() - Number(opt("--minutes", "60")) * 60_000;
  const dir = join(process.env.LOCALAPPDATA ?? "", "Roblox", "logs");
  const runs = readdirSync(dir)
    .filter((f) => /_Player_/.test(f) && !/CrashHandler/.test(f) && f.endsWith(".log"))
    .map((f) => join(dir, f))
    .filter((f) => statSync(f).mtimeMs >= after)
    .map((f) => parseLog(readFileSync(f, "utf8")))
    .filter(Boolean)
    .sort((a, b) => a.click.localeCompare(b.click));
  if (!runs.length) {
    console.log("No browser launches found in that window.");
    process.exit(1);
  }
  mkdirSync(dirname(out), { recursive: true });
  for (const r of runs) appendFileSync(out, `${JSON.stringify({ label, ...r })}\n`);
  console.table(runs);
  console.log(`Saved ${runs.length} launch(es) as "${label}" to ${out}.`);
  report(out);
}
