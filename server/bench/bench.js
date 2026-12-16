import { PRESETS, LIMITS, settingsCode } from "./presets.js";
import { validate } from "./validate.js";
import { estimate, hwKey, ramBucket, withoutOutliers } from "./estimate.js";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
export const RUN_TTL_MS = 6 * HOUR;
export const RUNS_PER_HOUR = 6;
export const MAX_SLOTS = 200;
export const MAX_WINDOWS_PER_SLOT = 120;
export const WINDOW_TTL_MS = 90 * DAY;
const TELEMETRY_MAX_BYTES = 32 * 1024;
const RESULT_MAX_BYTES = 256 * 1024;
const PUBLIC_MAX_BYTES = 8 * 1024;
const HALL_PAGE = 20;
export const MAX_PAGE = 100;
const ORIGIN = /^(https:\/\/(www\.)?roalt\.dev|https?:\/\/(localhost|127\.0\.0\.1)(:\d{1,5})?)$/;
const BASE32 = "abcdefghijklmnopqrstuvwxyz234567";
const RUN_ID = /^[a-z2-7]{16}$/;
const HIST_BUCKETS = 48;

const utf8 = new TextEncoder();

class Refusal extends Error {
  constructor(status, code, headers = {}) {
    super(code);
    this.status = status;
    this.code = code;
    this.headers = headers;
  }
}

const refuse = (status, code, headers) => {
  throw new Refusal(status, code, headers);
};

function json(status, body, extra = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store", ...extra },
  });
}

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

async function sha256(text) {
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", utf8.encode(text)));
  return Array.from(digest, (b) => b.toString(16).padStart(2, "0")).join("");
}

function runId() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => BASE32[b & 31]).join("");
}

function equalStrings(a, b) {
  const x = utf8.encode(a);
  const y = utf8.encode(b);
  if (x.length !== y.length) return false;
  let diff = 0;
  for (let i = 0; i < x.length; i++) diff |= x[i] ^ y[i];
  return diff === 0;
}

function bearer(request) {
  const header = request.headers.get("authorization") ?? "";
  return header.startsWith("Bearer ") ? header.slice(7) : "";
}

async function body(request, maxBytes) {
  const text = await request.text();
  if (utf8.encode(text).length > maxBytes) refuse(413, "too_large");
  try {
    const value = JSON.parse(text);
    if (value && typeof value === "object" && !Array.isArray(value)) return value;
  } catch {}
  refuse(400, "bad_request");
}

const isInt = (v, lo, hi) => Number.isInteger(v) && v >= lo && v <= hi;
const isNum = (v, lo, hi) => typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi;
const isText = (v, max) => typeof v === "string" && v.length > 0 && v.length <= max;
const orNull = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);

async function all(db, query, ...params) {
  return (await db.prepare(query).bind(...params).all()).results;
}

async function first(db, query, ...params) {
  return db.prepare(query).bind(...params).first();
}

async function run(db, query, ...params) {
  return db.prepare(query).bind(...params).run();
}

function cors(request) {
  const origin = request.headers.get("origin") ?? "";
  return ORIGIN.test(origin) ? { "access-control-allow-origin": origin, vary: "origin" } : { vary: "origin" };
}

function ipKey(request, env) {
  return sha256(`${env.IP_SALT ?? ""}:${request.headers.get("cf-connecting-ip") ?? "unknown"}`);
}

async function publicLimit(request, env) {
  const { success } = await env.PUBLIC_LIMIT.limit({ key: await ipKey(request, env) });
  if (!success) refuse(429, "rate_limited", { "retry-after": "60" });
}

function requireGameKey(request, env) {
  if (!env.GAME_KEY || !equalStrings(bearer(request), env.GAME_KEY)) refuse(401, "bad_key");
}

async function ownedRun(request, env, id, now) {
  if (!RUN_ID.test(id)) refuse(404, "no_run");
  const row = await first(env.DB, "SELECT * FROM runs WHERE id = ?", id);
  if (!row) refuse(404, "no_run");
  if (!equalStrings(await sha256(bearer(request)), row.secret_hash)) refuse(401, "bad_secret");
  return { ...row, expired: now - row.created_at > RUN_TTL_MS };
}

async function startRun(request, env, now) {
  const input = await body(request, 4096);
  if (!(input.preset in PRESETS) || !isInt(input.plannedMax, 1, MAX_SLOTS) || !isText(input.roaltVersion, 32) || !/^\d{1,20}$/.test(String(input.labPlaceId ?? ""))) {
    refuse(400, "bad_request");
  }
  const key = await ipKey(request, env);
  const recent = await all(env.DB, "SELECT at FROM rate WHERE key = ? AND at > ? ORDER BY at", key, now - HOUR);
  if (recent.length >= RUNS_PER_HOUR) {
    refuse(429, "rate_limited", { "retry-after": String(Math.ceil((recent[0].at + HOUR - now) / 1000)) });
  }
  const id = runId();
  const secret = b64url(crypto.getRandomValues(new Uint8Array(32)));
  await env.DB.batch([
    env.DB.prepare("INSERT INTO rate (key, at) VALUES (?, ?)").bind(key, now),
    env.DB.prepare("INSERT INTO runs (id, secret_hash, preset, planned_max, roalt_version, lab_place_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)").bind(
      id,
      await sha256(secret),
      input.preset,
      input.plannedMax,
      input.roaltVersion,
      String(input.labPlaceId),
      now,
    ),
  ]);
  return json(201, {
    runId: id,
    runSecret: secret,
    labPlaceId: String(input.labPlaceId),
    launchData: { v: 1, r: id, k: "{slot}", p: input.preset, m: 0 },
    targets: PRESETS[input.preset].targets,
    expiresAt: now + RUN_TTL_MS,
  });
}

function checkWindow(w) {
  return (
    RUN_ID.test(w?.run) &&
    isInt(w.slot, 0, MAX_SLOTS - 1) &&
    isInt(w.t0, 0, 9e15) &&
    isInt(w.t1, w.t0 + 1, 9e15) &&
    typeof w.rendering === "boolean" &&
    isInt(w.frames, 0, 1e6) &&
    isInt(w.prerender, 0, 1e6) &&
    isInt(w.heartbeat, 0, 1e6) &&
    Array.isArray(w.hist) &&
    w.hist.length === HIST_BUCKETS &&
    w.hist.every((c) => isInt(c, 0, 65535))
  );
}

async function telemetry(request, env, now) {
  requireGameKey(request, env);
  const input = await body(request, TELEMETRY_MAX_BYTES);
  if (!isInt(input.placeVersion, 1, 1e9) || !isText(input.workloadHash, 128) || !Array.isArray(input.windows) || !input.windows.every(checkWindow)) {
    refuse(400, "bad_request");
  }
  const perSlot = new Map();
  for (const w of input.windows) {
    const key = `${w.run}:${w.slot}`;
    perSlot.set(key, (perSlot.get(key) ?? 0) + 1);
    if (perSlot.get(key) > MAX_WINDOWS_PER_SLOT) refuse(413, "too_many_windows");
  }
  const runs = new Map();
  for (const id of new Set(input.windows.map((w) => w.run))) {
    const row = await first(env.DB, "SELECT planned_max, created_at, closed_at FROM runs WHERE id = ?", id);
    if (!row) refuse(404, "no_run");
    if (now - row.created_at > RUN_TTL_MS) refuse(410, "expired");
    if (row.closed_at !== null) refuse(409, "closed");
    runs.set(id, row);
  }
  const statements = [];
  for (const w of input.windows) {
    if (w.slot >= runs.get(w.run).planned_max) refuse(400, "slot");
    statements.push(
      env.DB.prepare(
        `INSERT OR IGNORE INTO windows (run_id, slot, t0, t1, rendering, frames, prerender, heartbeat, hist, ft_med, cpu_med, gpu_med, mem_total, mem_tags, ping, focused, quality, vw, vh, place_version, workload_hash, received_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      ).bind(
        w.run,
        w.slot,
        w.t0,
        w.t1,
        w.rendering ? 1 : 0,
        w.frames,
        w.prerender,
        w.heartbeat,
        JSON.stringify(w.hist),
        orNull(w.ftMed),
        orNull(w.cpuMed),
        orNull(w.gpuMed),
        orNull(w.memTotal),
        w.memTags && typeof w.memTags === "object" ? JSON.stringify(w.memTags).slice(0, 1024) : null,
        orNull(w.ping),
        w.focused ? 1 : 0,
        isInt(w.quality, 0, 21) ? w.quality : null,
        isInt(w.vw, 0, 16384) ? w.vw : null,
        isInt(w.vh, 0, 16384) ? w.vh : null,
        input.placeVersion,
        input.workloadHash,
        now,
      ),
    );
  }
  statements.push(
    env.DB.prepare("INSERT INTO meta (key, value) VALUES ('lab_version', ?) ON CONFLICT (key) DO UPDATE SET value = MAX(value, excluded.value)").bind(input.placeVersion),
  );
  await env.DB.batch(statements);
  return json(202, { stored: input.windows.length });
}

async function live(request, env, id, url, now) {
  await ownedRun(request, env, id, now);
  const since = Number(url.searchParams.get("since") ?? 0) || 0;
  const rows = await all(env.DB, "SELECT slot, t0, t1, rendering, frames, prerender, heartbeat, hist, ft_med FROM windows WHERE run_id = ? AND t1 > ? ORDER BY t0", id, since);
  return json(200, { windows: rows.map((r) => ({ ...r, hist: JSON.parse(r.hist), rendering: r.rendering === 1 })) });
}

function checkResult(input) {
  const hw = input.hardware;
  const stepsOk =
    Array.isArray(input.steps) &&
    input.steps.length > 0 &&
    input.steps.length <= MAX_SLOTS &&
    input.steps.every((s) => isInt(s?.n, 1, MAX_SLOTS) && isInt(s.t0, 0, 9e15) && isInt(s.t1, s.t0 + 1, 9e15) && (s.etw === undefined || (s.etw && typeof s.etw === "object")));
  return (
    stepsOk &&
    isInt(input.n, 0, MAX_SLOTS) &&
    typeof input.more === "boolean" &&
    LIMITS.includes(input.limit) &&
    typeof input.ac === "boolean" &&
    isNum(input.baselineCpuPct, 0, 100) &&
    input.hold &&
    typeof input.hold.passed === "boolean" &&
    hw &&
    isText(hw.cpu, 100) &&
    isInt(hw.threads, 1, 1024) &&
    isNum(hw.ramGb, 1, 4096) &&
    isText(hw.gpu, 100) &&
    isNum(hw.vramGb, 0, 1024) &&
    typeof hw.integrated === "boolean" &&
    isText(hw.osBuild, 32)
  );
}

async function hardwareId(db, hw) {
  const values = [hw.cpu, hw.threads, hw.ramGb, hw.gpu, hw.vramGb, hw.integrated ? 1 : 0, hw.osBuild];
  await run(db, "INSERT OR IGNORE INTO hardware (cpu, threads, ram_gb, gpu, vram_gb, integrated, os_build) VALUES (?, ?, ?, ?, ?, ?, ?)", ...values);
  return (await first(db, "SELECT id FROM hardware WHERE cpu = ? AND threads = ? AND ram_gb = ? AND gpu = ? AND vram_gb = ? AND integrated = ? AND os_build = ?", ...values)).id;
}

async function postResult(request, env, id, now) {
  const owned = await ownedRun(request, env, id, now);
  if (owned.expired) refuse(410, "expired");
  if (owned.closed_at !== null) refuse(409, "closed");
  const input = await body(request, RESULT_MAX_BYTES);
  if (!checkResult(input)) refuse(400, "rejected");
  const windows = await all(env.DB, "SELECT slot, t0, t1, frames, place_version, workload_hash FROM windows WHERE run_id = ?", id);
  const meta = await first(env.DB, "SELECT value FROM meta WHERE key = 'lab_version'");
  const verdict = validate(input, windows, { placeVersion: meta?.value ?? 0, workloadHash: env.WORKLOAD_HASH });
  const hwId = await hardwareId(env.DB, input.hardware);
  const key = hwKey({ cpu: input.hardware.cpu, gpu: input.hardware.gpu, ram_gb: input.hardware.ramGb });
  await env.DB.batch([
    env.DB.prepare(
      `INSERT INTO results (run_id, preset, n, more, limit_by, status, reasons, etw, stability, battery, hw_id, hw_key, steps, settings_code, created_at)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    ).bind(
      id,
      owned.preset,
      input.n,
      input.more ? 1 : 0,
      input.limit,
      verdict.status,
      JSON.stringify(verdict.reasons),
      verdict.etw ? 1 : 0,
      verdict.stability,
      input.ac ? 0 : 1,
      hwId,
      key,
      JSON.stringify(input.steps.map((s) => ({ n: s.n, t0: s.t0, t1: s.t1 }))),
      settingsCode(owned.preset),
      now,
    ),
    env.DB.prepare("UPDATE runs SET closed_at = ? WHERE id = ?").bind(now, id),
  ]);
  return json(201, { runId: id, status: verdict.status, reasons: verdict.reasons, etw: verdict.etw, stability: verdict.stability, settingsCode: settingsCode(owned.preset) });
}

const CARD_SELECT = `SELECT r.run_id, r.preset, r.n, r.more, r.limit_by, r.status, r.reasons, r.etw, r.stability, r.battery, r.hw_key, r.settings_code, r.created_at,
  h.cpu, h.threads, h.ram_gb, h.gpu, h.vram_gb, h.integrated FROM results r JOIN hardware h ON h.id = r.hw_id`;

function card(r) {
  return {
    id: r.run_id,
    preset: r.preset,
    n: r.n,
    more: r.more === 1,
    limit: r.limit_by,
    status: r.status,
    reasons: JSON.parse(r.reasons),
    etw: r.etw === 1,
    stability: r.stability,
    battery: r.battery === 1,
    hardware: { cpu: r.cpu, threads: r.threads, ramGb: r.ram_gb, gpu: r.gpu, vramGb: r.vram_gb, integrated: r.integrated === 1 },
    date: new Date(r.created_at).toISOString(),
    settingsCode: r.settings_code,
  };
}

function outlierFree(rows) {
  const byKey = new Map();
  for (const r of rows) byKey.set(r.hw_key, [...(byKey.get(r.hw_key) ?? []), r]);
  const kept = [];
  for (const group of byKey.values()) {
    const allowed = withoutOutliers(group.map((r) => r.n));
    const lo = allowed[0];
    const hi = allowed[allowed.length - 1];
    kept.push(...group.filter((r) => r.n >= lo && r.n <= hi));
  }
  return kept;
}

export async function hallPage(env, p, pageSize) {
  const preset = p.get("preset") ?? "P";
  const sort = p.get("sort") ?? "best";
  if (!(preset in PRESETS) || !["best", "cleanest", "all"].includes(sort)) refuse(400, "bad_request");
  const page = Math.max(0, Number.parseInt(p.get("page") ?? "0", 10) || 0);
  const cpu = (p.get("cpu") ?? "").toLowerCase();
  const gpu = (p.get("gpu") ?? "").toLowerCase();
  const ram = p.get("ram") ?? "";
  const status = sort === "all" ? "" : "AND r.status = 'verified' AND r.battery = 0";
  let rows = await all(env.DB, `${CARD_SELECT} WHERE r.preset = ? ${status} ORDER BY r.created_at DESC LIMIT 5000`, preset);
  rows = rows.filter((r) => (!cpu || r.cpu.toLowerCase().includes(cpu)) && (!gpu || r.gpu.toLowerCase().includes(gpu)) && (!ram || ramBucket(r.ram_gb) === ram));
  if (sort === "best") rows = outlierFree(rows).sort((a, b) => b.n - a.n || a.created_at - b.created_at);
  if (sort === "cleanest") rows = rows.filter((r) => r.stability !== null).sort((a, b) => b.stability - a.stability || b.n - a.n);
  const slice = rows.slice(page * pageSize, (page + 1) * pageSize);
  return { preset, sort, page, total: rows.length, cards: slice.map(card) };
}

function estimateQuery(p) {
  const preset = p.get("preset") ?? "P";
  const query = {
    cpu: p.get("cpu") ?? "",
    gpu: p.get("gpu") ?? "",
    threads: Number(p.get("threads")),
    ram_gb: Number(p.get("ram")),
    vram_gb: Number(p.get("vram") ?? 0),
    integrated: p.get("integrated") === "1" || p.get("integrated") === "true" ? 1 : 0,
  };
  if (!(preset in PRESETS) || !query.cpu || !query.gpu || !(query.threads > 0) || !(query.ram_gb > 0)) refuse(400, "bad_request");
  return { preset, query };
}

function verifiedFor(env, preset) {
  return all(
    env.DB,
    "SELECT r.n, r.hw_key, h.threads, h.ram_gb, h.vram_gb, h.integrated FROM results r JOIN hardware h ON h.id = r.hw_id WHERE r.preset = ? AND r.status = 'verified' AND r.battery = 0",
    preset,
  );
}

export async function estimateFor(env, p) {
  const { preset, query } = estimateQuery(p);
  return { preset, ...estimate(query, await verifiedFor(env, preset)) };
}

export async function estimatesFor(env, list) {
  const asked = list.map((q) => estimateQuery(new URLSearchParams(q)));
  const verified = new Map();
  for (const { preset } of asked) if (!verified.has(preset)) verified.set(preset, await verifiedFor(env, preset));
  return asked.map(({ preset, query }) => ({ preset, ...estimate(query, verified.get(preset)) }));
}

export async function cardFor(env, id) {
  if (!RUN_ID.test(id)) refuse(404, "no_result");
  const row = await first(env.DB, `${CARD_SELECT} WHERE r.run_id = ?`, id);
  if (!row) refuse(404, "no_result");
  return card(row);
}

async function publicResult(request, env, now) {
  requireGameKey(request, env);
  const input = await body(request, PUBLIC_MAX_BYTES);
  const s = input.scores;
  const score = (v) => v === undefined || v === null || isInt(v, 1, 20000);
  if (!isText(input.class, 64) || !isInt(input.quality, 1, 10) || !isInt(input.placeVersion, 1, 1e9) || !s || !score(s.overall) || !score(s.graphics) || !score(s.cpu) || !s.tests || typeof s.tests !== "object") {
    refuse(400, "bad_request");
  }
  await run(
    env.DB,
    "INSERT INTO public_results (class, quality, overall, graphics, cpu, tests, place_version, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    input.class,
    input.quality,
    s.overall ?? null,
    s.graphics ?? null,
    s.cpu ?? null,
    JSON.stringify(s.tests).slice(0, 2048),
    input.placeVersion,
    now,
  );
  return json(201, { ok: true });
}

async function deleteRun(request, env, id, now) {
  await ownedRun(request, env, id, now);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM windows WHERE run_id = ?").bind(id),
    env.DB.prepare("DELETE FROM results WHERE run_id = ?").bind(id),
    env.DB.prepare("DELETE FROM runs WHERE id = ?").bind(id),
  ]);
  return json(200, { deleted: id });
}

export async function handle(request, env, now) {
  const url = new URL(request.url);
  const path = url.pathname;
  const method = request.method;
  const open = cors(request);
  try {
    if (method === "OPTIONS") return new Response(null, { status: 204, headers: { ...open, "access-control-allow-methods": "GET" } });
    if (method === "POST" && path === "/v1/runs") return await startRun(request, env, now);
    if (method === "POST" && path === "/v1/lab/telemetry") return await telemetry(request, env, now);
    if (method === "POST" && path === "/v1/public/results") return await publicResult(request, env, now);
    if (method === "GET" && path === "/v1/hall") {
      await publicLimit(request, env);
      return json(200, await hallPage(env, url.searchParams, HALL_PAGE), { ...open, "cache-control": "public, max-age=60" });
    }
    if (method === "GET" && path === "/v1/estimate") {
      await publicLimit(request, env);
      return json(200, await estimateFor(env, url.searchParams), { ...open, "cache-control": "public, max-age=300" });
    }
    const runMatch = /^\/v1\/runs\/([^/]+)(\/live|\/result)?$/.exec(path);
    if (runMatch) {
      const [, id, tail] = runMatch;
      if (method === "GET" && tail === "/live") return await live(request, env, id, url, now);
      if (method === "POST" && tail === "/result") return await postResult(request, env, id, now);
      if (method === "DELETE" && !tail) return await deleteRun(request, env, id, now);
    }
    const resultMatch = /^\/v1\/results\/([^/]+)$/.exec(path);
    if (method === "GET" && resultMatch) {
      await publicLimit(request, env);
      return json(200, await cardFor(env, resultMatch[1]), open);
    }
    return json(404, { error: "not found", code: "not_found" });
  } catch (error) {
    if (error instanceof Refusal) return json(error.status, { error: error.code, code: error.code }, { ...(method === "GET" ? open : {}), ...error.headers });
    console.error(error);
    return json(500, { error: "internal", code: "internal" });
  }
}

export async function cleanup(env, now) {
  await env.DB.batch([
    env.DB.prepare("DELETE FROM rate WHERE at <= ?").bind(now - DAY),
    env.DB.prepare("DELETE FROM windows WHERE received_at <= ?").bind(now - WINDOW_TTL_MS),
    env.DB.prepare("DELETE FROM runs WHERE closed_at IS NULL AND created_at <= ? AND id NOT IN (SELECT run_id FROM results)").bind(now - DAY),
  ]);
}
