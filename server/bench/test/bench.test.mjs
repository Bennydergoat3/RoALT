import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";
import { handle, cleanup, hallPage, cardFor, estimateFor, estimatesFor, RUN_TTL_MS, MAX_WINDOWS_PER_SLOT } from "../bench.js";
import { validate } from "../validate.js";
import { estimate, withoutOutliers } from "../estimate.js";
import { settingsCode } from "../presets.js";

const SCHEMA = readFileSync(new URL("../schema.sql", import.meta.url), "utf8");
const T0 = Date.UTC(2026, 11, 15, 12);
const HASH = "wl-1";
const KEY = "game-key-1";

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec(SCHEMA);
  const statement = (query, params = []) => ({
    bind: (...next) => statement(query, next),
    all: async () => ({ results: db.prepare(query).all(...params) }),
    first: async () => db.prepare(query).get(...params) ?? null,
    run: async () => db.prepare(query).run(...params),
    exec: () => db.prepare(query).run(...params),
  });
  return {
    raw: db,
    prepare: (query) => statement(query),
    batch: async (statements) => {
      db.exec("BEGIN");
      try {
        for (const s of statements) s.exec();
        db.exec("COMMIT");
      } catch (error) {
        db.exec("ROLLBACK");
        throw error;
      }
    },
  };
}

function limiter(max) {
  const seen = new Map();
  return {
    limit: async ({ key }) => {
      seen.set(key, (seen.get(key) ?? 0) + 1);
      return { success: seen.get(key) <= max };
    },
  };
}

let env;
beforeEach(() => {
  env = { DB: d1(), GAME_KEY: KEY, WORKLOAD_HASH: HASH, IP_SALT: "salt", PUBLIC_LIMIT: limiter(60) };
});

function call(method, path, { body, auth, ip = "1.2.3.4", now = T0, origin } = {}) {
  const headers = { "cf-connecting-ip": ip };
  if (auth) headers.authorization = `Bearer ${auth}`;
  if (origin) headers.origin = origin;
  const request = new Request(`https://bench.test${path}`, { method, headers, body: body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body) });
  return handle(request, env, now).then(async (r) => ({ status: r.status, headers: r.headers, body: await r.json().catch(() => null) }));
}

async function startRun(extra = {}, ip = "1.2.3.4") {
  const r = await call("POST", "/v1/runs", { ip, body: { preset: "P", plannedMax: 4, roaltVersion: "1.9.0", labPlaceId: "123", ...extra } });
  assert.equal(r.status, 201);
  return r.body;
}

function hist(frames) {
  const h = new Array(48).fill(0);
  h[20] = frames;
  return h;
}

function win(run, slot, t0, frames = 100, seconds = 10) {
  return { run, slot, t0, t1: t0 + seconds * 1000, rendering: true, frames, prerender: frames, heartbeat: frames, hist: hist(frames), ftMed: 100, quality: 1, focused: false };
}

async function sendWindows(windows, { placeVersion = 5, workloadHash = HASH, now = T0 + 60_000, auth = KEY } = {}) {
  return call("POST", "/v1/lab/telemetry", { auth, now, body: { placeVersion, jobId: "job", workloadHash, windows } });
}

const HW = { cpu: "AMD Ryzen 7 7735HS", threads: 16, ramGb: 16, gpu: "NVIDIA GeForce RTX 4060 Laptop GPU", vramGb: 8, integrated: false, osBuild: "19044" };

function goodResult(overrides = {}) {
  return {
    n: 2,
    more: false,
    limit: "Ram",
    steps: [
      { n: 1, t0: T0, t1: T0 + 30_000, etw: { 0: 10 } },
      { n: 2, t0: T0 + 30_000, t1: T0 + 60_000, etw: { 0: 10, 1: 10 } },
    ],
    hold: { passed: true, firstFps: 10, endFps: 9.9 },
    ac: true,
    baselineCpuPct: 3,
    hardware: HW,
    ...overrides,
  };
}

let nextIp = 0;
async function fullRun({ result = {}, windowsFps = 10, hw = HW } = {}) {
  const r = await startRun({}, `10.0.0.${++nextIp}`);
  const frames = windowsFps * 10;
  const ws = [win(r.runId, 0, T0, frames), win(r.runId, 0, T0 + 30_000, frames), win(r.runId, 1, T0 + 30_000, frames)];
  assert.equal((await sendWindows(ws)).status, 202);
  const posted = await call("POST", `/v1/runs/${r.runId}/result`, { auth: r.runSecret, now: T0 + 120_000, body: goodResult({ hardware: hw, ...result }) });
  return { ...r, posted };
}

test("B1 a run gets an id, secret, launchData template and targets", async () => {
  const r = await startRun();
  assert.match(r.runId, /^[a-z2-7]{16}$/);
  assert.match(r.runSecret, /^[A-Za-z0-9_-]{43}$/);
  assert.deepEqual(r.launchData, { v: 1, r: r.runId, k: "{slot}", p: "P", m: 0 });
  assert.equal(r.targets.heartbeatRate, 9);
});

test("B1 a 7th run within an hour from one IP gets 429 with Retry-After", async () => {
  for (let i = 0; i < 6; i++) await startRun();
  const r = await call("POST", "/v1/runs", { body: { preset: "P", plannedMax: 4, roaltVersion: "1.9.0", labPlaceId: "123" } });
  assert.equal(r.status, 429);
  assert.equal(r.body.code, "rate_limited");
  assert.ok(Number(r.headers.get("retry-after")) > 0);
  const other = await call("POST", "/v1/runs", { ip: "5.6.7.8", body: { preset: "P", plannedMax: 4, roaltVersion: "1.9.0", labPlaceId: "123" } });
  assert.equal(other.status, 201);
});

test("B1 bad input is 400", async () => {
  for (const body of [{ preset: "X", plannedMax: 4, roaltVersion: "1", labPlaceId: "1" }, { preset: "P", plannedMax: 0, roaltVersion: "1", labPlaceId: "1" }, { preset: "P", plannedMax: 201, roaltVersion: "1", labPlaceId: "1" }]) {
    assert.equal((await call("POST", "/v1/runs", { body })).status, 400);
  }
  assert.equal((await call("POST", "/v1/runs", { body: "not json" })).status, 400);
});

test("B2 telemetry needs the game key", async () => {
  const r = await startRun();
  assert.equal((await sendWindows([win(r.runId, 0, T0)], { auth: "wrong" })).status, 401);
  assert.equal((await sendWindows([win(r.runId, 0, T0)], { auth: "" })).status, 401);
});

test("B2 telemetry for an unknown run is 404", async () => {
  assert.equal((await sendWindows([win("abcdefghabcdefgh", 0, T0)])).status, 404);
});

test("B2 telemetry for an expired run is 410", async () => {
  const r = await startRun();
  assert.equal((await sendWindows([win(r.runId, 0, T0)], { now: T0 + RUN_TTL_MS + 1 })).status, 410);
});

test("B2 telemetry for a closed run is 409", async () => {
  const run = await fullRun();
  assert.equal((await sendWindows([win(run.runId, 0, T0 + 90_000)])).status, 409);
});

test("B2 slot at or over plannedMax is rejected", async () => {
  const r = await startRun();
  assert.equal((await sendWindows([win(r.runId, 4, T0)])).status, 400);
});

test("B2 more than 120 windows per slot per call is rejected", async () => {
  const r = await startRun();
  const ws = Array.from({ length: MAX_WINDOWS_PER_SLOT + 1 }, (_, i) => win(r.runId, 0, T0 + i * 10_000));
  const res = await sendWindows(ws);
  assert.ok(res.status === 413);
});

test("B2 malformed windows are rejected and retries are idempotent", async () => {
  const r = await startRun();
  const bad = { ...win(r.runId, 0, T0), hist: [1, 2, 3] };
  assert.equal((await sendWindows([bad])).status, 400);
  assert.equal((await sendWindows([win(r.runId, 0, T0)])).status, 202);
  assert.equal((await sendWindows([win(r.runId, 0, T0)])).status, 202);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM windows").get().n, 1);
});

test("B3 live windows need the run secret", async () => {
  const r = await startRun();
  await sendWindows([win(r.runId, 0, T0), win(r.runId, 0, T0 + 10_000)]);
  assert.equal((await call("GET", `/v1/runs/${r.runId}/live`, { auth: "nope" })).status, 401);
  const live = await call("GET", `/v1/runs/${r.runId}/live?since=${T0 + 10_000}`, { auth: r.runSecret });
  assert.equal(live.status, 200);
  assert.equal(live.body.windows.length, 1);
  assert.equal(live.body.windows[0].hist.length, 48);
});

test("B4 a clean run is verified with a settings code", async () => {
  const run = await fullRun();
  assert.equal(run.posted.status, 201);
  assert.equal(run.posted.body.status, "verified");
  assert.deepEqual(run.posted.body.reasons, []);
  assert.equal(run.posted.body.settingsCode, settingsCode("P"));
  assert.match(run.posted.body.settingsCode, /^LAB1-[A-Za-z0-9_-]+$/);
});

test("B4 ETW and in-game FPS differing by more than 15% is a mismatch", async () => {
  const run = await fullRun({ windowsFps: 7 });
  assert.equal(run.posted.body.status, "unverified");
  assert.ok(run.posted.body.reasons.includes("mismatch"));
});

test("B4 a stale place version is unverified", async () => {
  const r = await startRun();
  await sendWindows([win(r.runId, 0, T0), win(r.runId, 0, T0 + 30_000), win(r.runId, 1, T0 + 30_000)], { placeVersion: 4 });
  const other = await startRun();
  await sendWindows([win(other.runId, 0, T0)], { placeVersion: 5 });
  const posted = await call("POST", `/v1/runs/${r.runId}/result`, { auth: r.runSecret, now: T0 + 120_000, body: goodResult() });
  assert.ok(posted.body.reasons.includes("stale-version"));
});

test("B4 a result after the run expired is 410", async () => {
  const r = await startRun();
  const posted = await call("POST", `/v1/runs/${r.runId}/result`, { auth: r.runSecret, now: T0 + RUN_TTL_MS + 1, body: goodResult() });
  assert.equal(posted.status, 410);
});

test("B4 malformed results are rejected and a second result is 409", async () => {
  const r = await startRun();
  const bad = await call("POST", `/v1/runs/${r.runId}/result`, { auth: r.runSecret, body: { n: 1 } });
  assert.equal(bad.status, 400);
  assert.equal(bad.body.code, "rejected");
  const run = await fullRun();
  const again = await call("POST", `/v1/runs/${run.runId}/result`, { auth: run.runSecret, now: T0 + 130_000, body: goodResult() });
  assert.equal(again.status, 409);
});

test("B4 validation matrix: each check fails on its own", () => {
  const windows = [
    { slot: 0, t0: T0, t1: T0 + 10_000, frames: 100, place_version: 5, workload_hash: HASH },
    { slot: 0, t0: T0 + 30_000, t1: T0 + 40_000, frames: 100, place_version: 5, workload_hash: HASH },
    { slot: 1, t0: T0 + 30_000, t1: T0 + 40_000, frames: 100, place_version: 5, workload_hash: HASH },
  ];
  const current = { placeVersion: 5, workloadHash: HASH };
  assert.equal(validate(goodResult(), windows, current).status, "verified");
  const cases = [
    ["missing-windows", goodResult(), windows.slice(0, 2), current],
    ["mismatch", goodResult({ steps: [{ n: 1, t0: T0, t1: T0 + 30_000, etw: { 0: 20 } }] }), windows, current],
    ["stale-version", goodResult(), windows, { ...current, placeVersion: 6 }],
    ["workload", goodResult(), windows, { ...current, workloadHash: "other" }],
    ["battery", goodResult({ ac: false }), windows, current],
    ["busy", goodResult({ baselineCpuPct: 10 }), windows, current],
    ["hold", goodResult({ hold: { passed: false, firstFps: 10, endFps: 10 } }), windows, current],
    ["unstable", goodResult({ hold: { passed: true, firstFps: 10, endFps: 9.6 } }), windows, current],
  ];
  for (const [reason, result, w, cur] of cases) {
    const v = validate(result, w, cur);
    assert.equal(v.status, "unverified", reason);
    assert.deepEqual(v.reasons, [reason], reason);
  }
});

test("B4 without ETW the run is judged on in-game windows only", () => {
  const windows = [{ slot: 0, t0: T0, t1: T0 + 10_000, frames: 100, place_version: 5, workload_hash: HASH }];
  const v = validate(goodResult({ steps: [{ n: 1, t0: T0, t1: T0 + 30_000 }] }), windows, { placeVersion: 5, workloadHash: HASH });
  assert.equal(v.status, "verified");
  assert.equal(v.etw, false);
});

test("L6 an empty hall returns no cards", async () => {
  const r = await call("GET", "/v1/hall?preset=P&sort=best", { origin: "https://roalt.dev" });
  assert.equal(r.status, 200);
  assert.deepEqual(r.body.cards, []);
  assert.equal(r.headers.get("access-control-allow-origin"), "https://roalt.dev");
});

test("B5 hall ranks best by N and cleanest by stability", async () => {
  await fullRun({ result: { n: 30 } });
  await fullRun({ result: { n: 34, hold: { passed: true, firstFps: 10, endFps: 9.75 } } });
  await fullRun({ result: { n: 20, ac: false } });
  const best = await call("GET", "/v1/hall?preset=P&sort=best");
  assert.deepEqual(best.body.cards.map((c) => c.n), [34, 30]);
  const cleanest = await call("GET", "/v1/hall?preset=P&sort=cleanest");
  assert.deepEqual(cleanest.body.cards.map((c) => c.n), [30, 34]);
  const all = await call("GET", "/v1/hall?preset=P&sort=all");
  assert.equal(all.body.cards.length, 3);
  const filtered = await call("GET", "/v1/hall?preset=P&sort=best&ram=32");
  assert.equal(filtered.body.cards.length, 0);
});

test("B6 an outlier is excluded from Best and estimates but listed in All", async () => {
  for (const n of [30, 31, 29, 30]) await fullRun({ result: { n } });
  await fullRun({ result: { n: 90 } });
  const best = await call("GET", "/v1/hall?preset=P&sort=best");
  assert.ok(!best.body.cards.some((c) => c.n === 90));
  const all = await call("GET", "/v1/hall?preset=P&sort=all");
  assert.ok(all.body.cards.some((c) => c.n === 90));
  const est = await call("GET", `/v1/estimate?preset=P&cpu=${encodeURIComponent(HW.cpu)}&gpu=${encodeURIComponent(HW.gpu)}&threads=16&ram=16&vram=8`);
  assert.equal(est.body.basis, "exact");
  assert.equal(est.body.samples, 4);
  assert.equal(est.body.uncertainty, "high");
  assert.equal(est.body.n_median, 30);
});

test("B6 hardware never seen uses similar hardware, nothing at all is none", async () => {
  const none = await call("GET", "/v1/estimate?preset=P&cpu=x&gpu=y&threads=8&ram=8");
  assert.equal(none.body.basis, "none");
  await fullRun({ result: { n: 30 } });
  const similar = await call("GET", "/v1/estimate?preset=P&cpu=Intel%20i5&gpu=Intel%20UHD&threads=12&ram=16&vram=0&integrated=1");
  assert.equal(similar.body.basis, "similar");
  assert.equal(similar.body.uncertainty, "high");
  assert.equal(similar.body.n_p25, 30);
});

test("B6 uncertainty labels follow sample counts", () => {
  const verified = (count) => Array.from({ length: count }, () => ({ n: 10, hw_key: "a|16|b" }));
  const q = { cpu: "a", gpu: "b", ram_gb: 16, threads: 8, vram_gb: 4, integrated: 0 };
  assert.equal(estimate(q, verified(5)).uncertainty, "high");
  assert.equal(estimate(q, verified(20)).uncertainty, "medium");
  assert.equal(estimate(q, verified(21)).uncertainty, "low");
  assert.deepEqual(withoutOutliers([10, 10, 10, 10]), [10, 10, 10, 10]);
});

test("B7 a single result card", async () => {
  const run = await fullRun();
  const r = await call("GET", `/v1/results/${run.runId}`);
  assert.equal(r.status, 200);
  assert.equal(r.body.n, 2);
  assert.equal(r.body.hardware.cpu, HW.cpu);
  const missing = await call("GET", "/v1/results/abcdefghabcdefgh", { origin: "https://www.roalt.dev" });
  assert.equal(missing.status, 404);
  assert.equal(missing.headers.get("access-control-allow-origin"), "https://www.roalt.dev", "roalt.dev can tell a missing result from an outage");
});

test("B8 anonymous public results need the game key and valid scores", async () => {
  const body = { class: "KeyboardAndMouse:Large", quality: 5, placeVersion: 3, scores: { overall: 1000, graphics: 1100, cpu: 900, tests: { T1: 1100 } } };
  assert.equal((await call("POST", "/v1/public/results", { body })).status, 401);
  assert.equal((await call("POST", "/v1/public/results", { auth: KEY, body })).status, 201);
  assert.equal((await call("POST", "/v1/public/results", { auth: KEY, body: { ...body, quality: 0 } })).status, 400);
  assert.equal((await call("POST", "/v1/public/results", { auth: KEY, body: { ...body, scores: { ...body.scores, overall: 50000 } } })).status, 400);
});

test("B10 deleting a run removes it from the hall at once", async () => {
  const run = await fullRun();
  assert.equal((await call("DELETE", `/v1/runs/${run.runId}`, { auth: "wrong" })).status, 401);
  assert.equal((await call("DELETE", `/v1/runs/${run.runId}`, { auth: run.runSecret })).status, 200);
  assert.deepEqual((await call("GET", "/v1/hall?preset=P&sort=all")).body.cards, []);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM windows").get().n, 0);
});

test("cleanup drops rate rows after 24 h and stale open runs", async () => {
  await startRun();
  await cleanup(env, T0 + 25 * 60 * 60 * 1000);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM rate").get().n, 0);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM runs").get().n, 0);
});

test("unknown routes are 404", async () => {
  assert.equal((await call("GET", "/nope")).status, 404);
});

test("P1 only roalt.dev and localhost pages may read the public endpoints", async () => {
  for (const origin of ["https://roalt.dev", "https://www.roalt.dev", "http://localhost:5173", "http://127.0.0.1"]) {
    const r = await call("GET", "/v1/hall?preset=P", { origin });
    assert.equal(r.headers.get("access-control-allow-origin"), origin);
    assert.equal(r.headers.get("vary"), "origin");
  }
  for (const origin of ["https://evil.example", "https://roalt.dev.evil.example", "http://roalt.dev", "null"]) {
    const r = await call("GET", "/v1/estimate?preset=P&cpu=x&gpu=y&threads=8&ram=8", { origin });
    assert.equal(r.status, 200);
    assert.equal(r.headers.get("access-control-allow-origin"), null);
  }
  const preflight = await handle(new Request("https://bench.test/v1/hall", { method: "OPTIONS", headers: { origin: "https://evil.example" } }), env, T0);
  assert.equal(preflight.headers.get("access-control-allow-origin"), null);
});

test("P1 RoALT's own calls carry no Origin and still work", async () => {
  const r = await call("GET", "/v1/estimate?preset=P&cpu=x&gpu=y&threads=8&ram=8");
  assert.equal(r.status, 200);
  assert.equal(r.body.basis, "none");
});

test("P1 public reads are limited per IP, other IPs and run uploads are not", async () => {
  env.PUBLIC_LIMIT = limiter(2);
  assert.equal((await call("GET", "/v1/hall?preset=P")).status, 200);
  assert.equal((await call("GET", "/v1/estimate?preset=P&cpu=x&gpu=y&threads=8&ram=8")).status, 200);
  const over = await call("GET", "/v1/results/abcdefghabcdefgh", { origin: "https://roalt.dev" });
  assert.equal(over.status, 429);
  assert.equal(over.body.code, "rate_limited");
  assert.equal(over.headers.get("retry-after"), "60");
  assert.equal(over.headers.get("access-control-allow-origin"), "https://roalt.dev");
  assert.equal((await call("GET", "/v1/hall?preset=P", { ip: "5.6.7.8" })).status, 200);
  await startRun();
});

test("P1 the data entrypoint pages by the caller's size and refuses like the routes", async () => {
  for (let i = 0; i < 25; i++) await fullRun({ result: { n: 10 + i } });
  const p = new URLSearchParams({ preset: "P", sort: "all" });
  assert.equal((await hallPage(env, p, 100)).cards.length, 25);
  assert.equal((await hallPage(env, p, 20)).cards.length, 20);
  await assert.rejects(hallPage(env, new URLSearchParams({ preset: "nope" }), 20), { message: "bad_request" });
  await assert.rejects(cardFor(env, "abcdefghabcdefgh"), { message: "no_result" });
});

test("P2 batch estimates answer exactly like one estimate each, and refuse a bad item", async () => {
  for (let i = 0; i < 5; i++) await fullRun({ result: { n: 10 + i } });
  const queries = ["preset=P&cpu=x&gpu=y&threads=8&ram=8", "preset=P&cpu=Intel%20i5&gpu=Intel%20UHD&threads=12&ram=16&vram=0&integrated=1"];
  const batch = await estimatesFor(env, queries);
  for (const [i, q] of queries.entries()) assert.deepEqual(batch[i], await estimateFor(env, new URLSearchParams(q)));
  await assert.rejects(estimatesFor(env, [queries[0], "preset=nope&cpu=x&gpu=y&threads=8&ram=8"]), { message: "bad_request" });
});
