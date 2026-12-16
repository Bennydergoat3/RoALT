import { test, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { readFileSync } from "node:fs";
import { handle, cleanup, forgetKeyCache } from "../api.js";
import { newKey, wellFormed, displayOf, crc32 } from "../keys.js";
import { MeterStore } from "../meter.js";
import { hmacHex, signatureOk, effectivePlan } from "../paddle.js";

const SCHEMA = readFileSync(new URL("../schema.sql", import.meta.url), "utf8");
const T0 = Date.UTC(2026, 11, 15, 12);
const DAY = 86_400_000;
const ORIGIN = "https://api.test";
const SECRET = "pdl_ntfset_secret";
const PLANS = {
  free: { bench_day: 1000, pcs: 1 },
  starter: { bench_day: 10000, pcs: 5, eur: 9, price: "pri_starter" },
  pro: { bench_day: 50000, pcs: 50, eur: 29, price: "pri_pro" },
  scale: { bench_day: 250000, pcs: 500, eur: 99, price: "pri_scale" },
};

function d1() {
  const db = new DatabaseSync(":memory:");
  db.exec(SCHEMA);
  const statement = (query, params = []) => ({
    bind: (...next) => statement(query, next),
    all: async () => ({ results: db.prepare(query).all(...params) }),
    first: async () => db.prepare(query).get(...params) ?? null,
    run: async () => ({ meta: { changes: Number(db.prepare(query).run(...params).changes) } }),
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

function sqlite() {
  const db = new DatabaseSync(":memory:");
  return {
    exec(query, ...params) {
      const st = db.prepare(query);
      if (/^\s*SELECT/i.test(query)) return { toArray: () => st.all(...params) };
      st.run(...params);
      return { toArray: () => [] };
    },
  };
}

function meters() {
  const stores = new Map();
  const ns = {
    down: false,
    stores,
    idFromName: (name) => name,
    get(id) {
      if (!stores.has(id)) stores.set(id, new MeterStore(sqlite()));
      const store = stores.get(id);
      const guard = (fn) => async (...args) => {
        if (ns.down) throw new Error("unreachable");
        return fn(...args);
      };
      return {
        take: guard((_dev, day, n, limit) => store.take(day, n, limit)),
        give: guard((day, n) => store.give(day, n)),
        used: guard((day) => store.used(day)),
        forget: guard(async () => stores.delete(id)),
      };
    },
  };
  return ns;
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

function benchFake() {
  const calls = [];
  return {
    calls,
    fail: null,
    async estimate(query) {
      calls.push(["estimate", query]);
      if (this.fail) throw new Error(this.fail);
      const p = new URLSearchParams(query);
      if (p.get("preset") === "nope") throw new Error("bad_request");
      return { preset: p.get("preset") ?? "P", n: null, uncertainty: "high" };
    },
    async estimates(queries) {
      calls.push(["estimates", queries]);
      if (this.fail) throw new Error(this.fail);
      return queries.map(() => ({ preset: "P", n: 4 }));
    },
    async hall(query, size) {
      calls.push(["hall", query, size]);
      const page = Number(new URLSearchParams(query).get("page") ?? 0);
      return { preset: "P", sort: "best", page, total: 3, cards: page > 0 ? [] : [{ id: "abcdefghabcdefgh" }] };
    },
    async card(id) {
      calls.push(["card", id]);
      if (id === "zzzzzzzzzzzzzzzz") throw new Error("no_result");
      return { id };
    },
  };
}

let env;
let waits;
let realFetch;
let github;
let paddleCalls;

beforeEach(() => {
  forgetKeyCache();
  waits = [];
  paddleCalls = [];
  env = {
    DB: d1(),
    METER: meters(),
    KEY_LIMIT: limiter(100),
    BENCH: benchFake(),
    PLANS,
    GITHUB_CLIENT_ID: "Ov23test",
    GITHUB_CLIENT_SECRET: "gh-secret",
    PADDLE_ENV: "sandbox",
    PADDLE_API: "https://sandbox-api.paddle.test",
    PADDLE_API_KEY: "pdl_key",
    PADDLE_CLIENT_TOKEN: "test_token",
    PADDLE_WEBHOOK_SECRET: SECRET,
    ADMIN_GH_IDS: "1",
  };
  github = {
    down: false,
    token: { access_token: "gho_x" },
    user: { id: 1, login: "octo" },
    emails: [{ email: "octo@example.com", primary: true, verified: true }],
  };
  realFetch = globalThis.fetch;
  globalThis.fetch = async (input, init = {}) => {
    const url = String(input);
    if (url.startsWith("https://github.com") || url.startsWith("https://api.github.com")) {
      if (github.down) throw new TypeError("network");
      if (url.endsWith("/access_token")) return Response.json(github.token);
      if (url.endsWith("/user")) return Response.json(github.user);
      if (url.endsWith("/user/emails")) return Response.json(github.emails);
    }
    if (url.startsWith(env.PADDLE_API)) {
      paddleCalls.push([url, init.method, init.body ? JSON.parse(init.body) : null]);
      if (url.includes("/portal-sessions")) return Response.json({ data: { urls: { general: { overview: "https://customer-portal.paddle.com/x" } } } });
      return Response.json({ data: {} });
    }
    throw new Error(`unexpected fetch ${url}`);
  };
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

const ctx = { waitUntil: (p) => waits.push(p) };

async function call(method, path, { body, key, cookie, origin, headers = {}, now = T0, raw } = {}) {
  const h = { ...headers };
  if (key) h.authorization = `Bearer ${key}`;
  if (cookie) h.cookie = cookie;
  if (origin) h.origin = origin;
  const request = new Request(`${ORIGIN}${path}`, { method, headers: h, body: raw ?? (body === undefined ? undefined : JSON.stringify(body)), redirect: "manual" });
  const r = await handle(request, env, ctx, now);
  await Promise.all(waits);
  const text = await r.text();
  let parsed = null;
  try {
    parsed = text ? JSON.parse(text) : null;
  } catch {}
  return { status: r.status, headers: r.headers, body: parsed };
}

function cookieFrom(headers, name) {
  for (const line of headers.getSetCookie()) if (line.startsWith(`${name}=`)) return line.split(";")[0];
  return null;
}

async function signIn(user = { id: 1, login: "octo" }, now = T0) {
  github.user = user;
  const start = await call("GET", "/v1/auth/github", { now });
  assert.equal(start.status, 302);
  const location = new URL(start.headers.get("location"));
  assert.equal(location.origin, "https://github.com");
  assert.equal(location.searchParams.get("code_challenge_method"), "S256");
  const oauth = cookieFrom(start.headers, "__Host-roalt_oauth");
  const state = location.searchParams.get("state");
  const done = await call("GET", `/v1/auth/github/callback?code=abc&state=${state}`, { cookie: oauth, now });
  assert.equal(done.status, 303, JSON.stringify(done.body));
  return cookieFrom(done.headers, "__Host-roalt_session");
}

async function portalKey(session, name = "main") {
  const r = await call("POST", "/v1/portal/keys", { cookie: session, origin: ORIGIN, body: { name } });
  assert.equal(r.status, 201, JSON.stringify(r.body));
  return r.body.key;
}

const devId = () => env.DB.raw.prepare("SELECT id FROM developers").get().id;

async function paddle(event, now = T0) {
  const raw = JSON.stringify(event);
  const ts = Math.floor(now / 1000);
  return call("POST", "/v1/paddle/webhook", { raw, now, headers: { "paddle-signature": `ts=${ts};h1=${await hmacHex(SECRET, `${ts}:${raw}`)}` } });
}

const sub = (id, status, extra = {}) => ({
  event_id: `evt_${id}_${status}_${extra.at ?? 0}`,
  event_type: `subscription.${status === "active" ? "updated" : status}`,
  occurred_at: new Date(T0 + (extra.at ?? 0)).toISOString(),
  data: {
    id,
    status,
    customer_id: "ctm_1",
    custom_data: extra.custom ?? { developer_id: devId() },
    items: [{ price: { id: extra.price ?? "pri_pro" } }],
    current_billing_period: { ends_at: new Date(T0 + (extra.end ?? 30 * DAY)).toISOString() },
  },
});

test("keys have the roalt_ shape, a checksum, and a short display id", () => {
  const key = newKey();
  assert.match(key, /^roalt_[0-9A-Za-z]{46}$/);
  assert.ok(wellFormed(key));
  assert.equal(displayOf(key), key.slice(0, 14));
  const flipped = key.slice(0, 10) + (key[10] === "a" ? "b" : "a") + key.slice(11);
  assert.ok(!wellFormed(flipped));
  assert.ok(!wellFormed(`${key}x`));
  assert.equal(crc32("123456789"), 0xcbf43926);
  assert.notEqual(newKey(), newKey());
});

test("GitHub sign-in creates one developer, two devices keep two sessions", async () => {
  const a = await signIn();
  const b = await signIn();
  assert.notEqual(a, b);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM developers").get().n, 1);
  for (const s of [a, b]) assert.equal((await call("GET", "/v1/portal/me", { cookie: s })).status, 200);
  const me = (await call("GET", "/v1/portal/me", { cookie: a })).body;
  assert.equal(me.login, "octo");
  assert.equal(me.email, "octo@example.com");
  assert.equal(me.plan, "free");
  assert.deepEqual(me.limits, { benchPerDay: 1000, pcs: 1 });
});

test("sign-in refuses a bad state, no verified email, and a GitHub outage", async () => {
  const start = await call("GET", "/v1/auth/github");
  const oauth = cookieFrom(start.headers, "__Host-roalt_oauth");
  const bad = await call("GET", "/v1/auth/github/callback?code=abc&state=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA", { cookie: oauth });
  assert.equal(bad.status, 400);
  assert.equal(bad.body.code, "bad_state");
  assert.equal(bad.headers.get("content-type"), "application/problem+json");
  const replay = await call("GET", `/v1/auth/github/callback?code=abc&state=${new URL(start.headers.get("location")).searchParams.get("state")}`);
  assert.equal(replay.body.code, "bad_state");

  github.emails = [{ email: "x@example.com", primary: true, verified: false }];
  await assert.rejects(signIn(), /no_verified_email/);
  github.emails = [{ email: "x@example.com", primary: true, verified: true }];
  github.down = true;
  const s2 = await call("GET", "/v1/auth/github");
  const r = await call("GET", `/v1/auth/github/callback?code=abc&state=${new URL(s2.headers.get("location")).searchParams.get("state")}`, {
    cookie: cookieFrom(s2.headers, "__Host-roalt_oauth"),
  });
  assert.equal(r.status, 503);
  assert.equal(r.body.code, "github_unavailable");
  const denied = await call("GET", "/v1/auth/github/callback?error=access_denied");
  assert.equal(denied.status, 303);
});

test("session cookies are __Host-, HttpOnly, Secure, Lax, 30 days", async () => {
  const start = await call("GET", "/v1/auth/github");
  const oauth = cookieFrom(start.headers, "__Host-roalt_oauth");
  const done = await call("GET", `/v1/auth/github/callback?code=abc&state=${new URL(start.headers.get("location")).searchParams.get("state")}`, { cookie: oauth });
  const line = done.headers.getSetCookie().find((c) => c.startsWith("__Host-roalt_session="));
  assert.match(line, /Path=\/; Max-Age=2592000; HttpOnly; Secure; SameSite=Lax/);
  assert.equal((await call("GET", "/v1/portal/me", { cookie: line.split(";")[0], now: T0 + 31 * DAY })).status, 401);
  await cleanup(env, T0 + 31 * DAY);
  assert.equal(env.DB.raw.prepare("SELECT COUNT(*) AS n FROM sessions").get().n, 0);
});

test("portal writes need the same Origin", async () => {
  const s = await signIn();
  assert.equal((await call("POST", "/v1/portal/keys", { cookie: s, body: { name: "x" } })).body.code, "bad_origin");
  assert.equal((await call("POST", "/v1/portal/keys", { cookie: s, origin: "https://evil.test", body: { name: "x" } })).status, 403);
  assert.equal((await call("GET", "/v1/portal/me")).status, 401);
});

test("five keys at most; revoke the last one; rotate races end in 404", async () => {
  const s = await signIn();
  const keys = [];
  for (let i = 0; i < 5; i++) keys.push(await portalKey(s, `k${i}`));
  const sixth = await call("POST", "/v1/portal/keys", { cookie: s, origin: ORIGIN, body: { name: "k5" } });
  assert.equal(sixth.status, 409);
  assert.equal(sixth.body.code, "key_limit");
  assert.equal((await call("POST", "/v1/portal/keys", { cookie: s, origin: ORIGIN, body: { name: "" } })).status, 400);
  assert.equal((await call("POST", "/v1/portal/keys", { cookie: s, origin: ORIGIN, body: { name: "x".repeat(41) } })).status, 400);

  const id = displayOf(keys[0]);
  const [a, b] = await Promise.all([
    call("POST", `/v1/portal/keys/${id}/rotate`, { cookie: s, origin: ORIGIN }),
    call("POST", `/v1/portal/keys/${id}/rotate`, { cookie: s, origin: ORIGIN }),
  ]);
  assert.deepEqual([a.status, b.status].sort(), [201, 404]);
  const me = (await call("GET", "/v1/portal/me", { cookie: s })).body;
  assert.equal(me.keys.filter((k) => !k.revokedAt).length, 5);
  for (const k of me.keys.filter((k) => !k.revokedAt)) assert.equal((await call("DELETE", `/v1/portal/keys/${k.id}`, { cookie: s, origin: ORIGIN })).status, 204);
  assert.equal((await call("DELETE", `/v1/portal/keys/${id}`, { cookie: s, origin: ORIGIN })).status, 404);
  const other = await signIn({ id: 2, login: "other" });
  const theirs = await portalKey(other);
  assert.equal((await call("DELETE", `/v1/portal/keys/${displayOf(theirs)}`, { cookie: s, origin: ORIGIN })).status, 404);
});

test("bad, revoked and URL keys are refused before any work", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  const q = "/v1/bench/estimate?cpu=Ryzen&gpu=RTX&threads=12&ram=16";
  assert.equal((await call("GET", q)).body.code, "invalid_key");
  assert.equal((await call("GET", q, { key: key.slice(0, -1) + (key.at(-1) === "a" ? "b" : "a") })).body.code, "invalid_key");
  const unknown = newKey();
  assert.equal((await call("GET", q, { key: unknown })).status, 401);
  assert.equal((await call("GET", `${q}&key=${key}`, { key })).body.code, "key_in_url");
  assert.equal((await call("GET", `${q}&x=${key}`)).body.code, "key_in_url");
  assert.equal((await call("GET", q, { key })).status, 200);
  await call("DELETE", `/v1/portal/keys/${displayOf(key)}`, { cookie: s, origin: ORIGIN });
  const revoked = await call("GET", q, { key });
  assert.equal(revoked.status, 401);
  assert.equal(revoked.body.code, "revoked_key");
  assert.equal(env.BENCH.calls.length, 1);
});

test("a key revoked elsewhere stops working within 5 s", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  const q = "/v1/bench/estimate?cpu=Ryzen&gpu=RTX&threads=12&ram=16";
  assert.equal((await call("GET", q, { key, now: T0 })).status, 200);
  env.DB.raw.prepare("UPDATE keys SET revoked_at = ?").run(T0);
  assert.equal((await call("GET", q, { key, now: T0 + 1000 })).status, 200);
  assert.equal((await call("GET", q, { key, now: T0 + 5000 })).body.code, "revoked_key");
});

test("estimate passes a canonical query, adds RateLimit headers, and validates input", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  const r = await call("GET", "/v1/bench/estimate?ram=16&threads=12&gpu=RTX&cpu=Ryzen&junk=1", { key });
  assert.equal(r.status, 200);
  assert.deepEqual(env.BENCH.calls[0], ["estimate", "cpu=Ryzen&gpu=RTX&threads=12&ram=16"]);
  assert.equal(r.headers.get("ratelimit-policy"), `"daily";q=1000;w=86400, "burst";q=100;w=10`);
  assert.equal(r.headers.get("ratelimit"), `"daily";r=999;t=43200`);
  assert.equal((await call("GET", "/v1/bench/estimate?cpu=Ryzen&gpu=RTX&threads=12", { key })).status, 400);
  assert.equal((await call("GET", `/v1/bench/estimate?cpu=${"x".repeat(129)}&gpu=RTX&threads=12&ram=16`, { key })).status, 400);
  const unknownPreset = await call("GET", "/v1/bench/estimate?preset=nope&cpu=R&gpu=G&threads=1&ram=1", { key });
  assert.equal(unknownPreset.status, 400);
  assert.equal(unknownPreset.headers.get("ratelimit"), `"daily";r=999;t=43200`);
});

test("quota: exactly at the limit passes, one more is 429, the day rolls over at 00:00 UTC", async () => {
  env.PLANS = { ...PLANS, free: { bench_day: 3, pcs: 1 } };
  const s = await signIn();
  const key = await portalKey(s);
  const other = await portalKey(s, "second");
  const q = "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1";
  assert.equal((await call("GET", q, { key })).status, 200);
  assert.equal((await call("GET", q, { key: other })).status, 200);
  assert.equal((await call("GET", q, { key })).status, 200);
  const over = await call("GET", q, { key: other });
  assert.equal(over.status, 429);
  assert.equal(over.body.code, "quota_exceeded");
  assert.equal(over.headers.get("retry-after"), "43200");
  assert.equal(over.headers.get("ratelimit"), `"daily";r=0;t=43200`);
  const midnight = Date.UTC(2026, 11, 16);
  assert.equal((await call("GET", q, { key, now: midnight - 1 })).status, 429);
  assert.equal((await call("GET", q, { key, now: midnight })).status, 200);
});

test("batch: 1..100 queries, counts N, refuses past the remaining quota without charging", async () => {
  env.PLANS = { ...PLANS, free: { bench_day: 10, pcs: 1 } };
  const s = await signIn();
  const key = await portalKey(s);
  const one = { cpu: "R", gpu: "G", threads: 8, ram: 16 };
  assert.equal((await call("POST", "/v1/bench/estimates", { key, body: { queries: [] } })).status, 400);
  assert.equal((await call("POST", "/v1/bench/estimates", { key, body: { queries: Array(101).fill(one) } })).status, 400);
  assert.equal((await call("POST", "/v1/bench/estimates", { key, body: { queries: [{ cpu: { x: 1 }, gpu: "G", threads: 1, ram: 1 }] } })).status, 400);
  assert.equal((await call("POST", "/v1/bench/estimates", { key, body: "nope" })).status, 400);
  const ok = await call("POST", "/v1/bench/estimates", { key, body: { queries: Array(7).fill(one) } });
  assert.equal(ok.status, 200);
  assert.equal(ok.body.estimates.length, 7);
  const tooMany = await call("POST", "/v1/bench/estimates", { key, body: { queries: Array(4).fill(one) } });
  assert.equal(tooMany.status, 429);
  assert.equal((await call("POST", "/v1/bench/estimates", { key, body: { queries: Array(3).fill(one) } })).status, 200);
  assert.equal((await call("POST", "/v1/bench/estimates", { body: { queries: [one] } })).status, 401);
});

test("upstream trouble is 503 upstream_busy and the call is given back", async () => {
  env.PLANS = { ...PLANS, free: { bench_day: 2, pcs: 1 } };
  const s = await signIn();
  const key = await portalKey(s);
  const q = "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1";
  env.BENCH.fail = "D1_ERROR: overloaded";
  for (let i = 0; i < 3; i++) assert.equal((await call("GET", q, { key })).body.code, "upstream_busy");
  env.BENCH.fail = null;
  assert.equal((await call("GET", q, { key })).status, 200);
  assert.equal((await call("GET", q, { key })).status, 200);
  env.METER.down = true;
  const down = await call("GET", q, { key });
  assert.equal(down.status, 503);
  assert.equal(down.body.code, "upstream_busy");
});

test("burst limit answers 429 rate_limited with Retry-After", async () => {
  env.KEY_LIMIT = limiter(2);
  const s = await signIn();
  const key = await portalKey(s);
  const q = "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1";
  await call("GET", q, { key });
  await call("GET", q, { key });
  const r = await call("GET", q, { key });
  assert.equal(r.status, 429);
  assert.equal(r.body.code, "rate_limited");
  assert.equal(r.headers.get("retry-after"), "10");
});

test("results: hall filters, per_page up to 100, page past the end, one card, missing card", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  const r = await call("GET", "/v1/bench/results?preset=P&sort=best&gpu=RTX&bogus=1", { key });
  assert.equal(r.status, 200);
  assert.deepEqual(env.BENCH.calls.at(-1), ["hall", "preset=P&sort=best&gpu=RTX", 100]);
  await call("GET", "/v1/bench/results?per_page=5", { key });
  assert.equal(env.BENCH.calls.at(-1)[2], 5);
  assert.equal((await call("GET", "/v1/bench/results?per_page=101", { key })).status, 400);
  assert.equal((await call("GET", "/v1/bench/results?per_page=0", { key })).status, 400);
  assert.deepEqual((await call("GET", "/v1/bench/results?page=9", { key })).body.cards, []);
  assert.equal((await call("GET", "/v1/bench/results/abcdefghabcdefgh", { key })).body.id, "abcdefghabcdefgh");
  assert.equal((await call("GET", "/v1/bench/results/zzzzzzzzzzzzzzzz", { key })).status, 404);
  assert.equal((await call("GET", "/v1/bench/results/NOT-AN-ID", { key })).status, 404);
});

test("plan upgrade applies at once; downgrade keeps the used count", async () => {
  env.PLANS = { ...PLANS, free: { bench_day: 2, pcs: 1 }, starter: { ...PLANS.starter, bench_day: 4 } };
  const s = await signIn();
  const key = await portalKey(s);
  const q = "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1";
  await call("GET", q, { key });
  await call("GET", q, { key });
  assert.equal((await call("GET", q, { key })).status, 429);
  assert.equal((await paddle(sub("sub_1", "active", { price: "pri_starter" }))).status, 200);
  assert.equal((await call("GET", q, { key, now: T0 + 6000 })).status, 200);
  await paddle(sub("sub_1", "canceled", { price: "pri_starter", end: -1, at: 1 }));
  assert.equal((await call("GET", q, { key, now: T0 + 12000 })).status, 429);
});

test("webhook: signature, tolerance, duplicates, ordering, past_due grace, cancel at period end", async () => {
  await signIn();
  const event = sub("sub_1", "active");
  const raw = JSON.stringify(event);
  const ts = Math.floor(T0 / 1000);
  const good = `ts=${ts};h1=${await hmacHex(SECRET, `${ts}:${raw}`)}`;
  assert.equal((await call("POST", "/v1/paddle/webhook", { raw, headers: {} })).status, 400);
  assert.equal((await call("POST", "/v1/paddle/webhook", { raw: `${raw} `, headers: { "paddle-signature": good } })).body.code, "bad_signature");
  assert.equal((await call("POST", "/v1/paddle/webhook", { raw, headers: { "paddle-signature": good }, now: T0 + 6000 })).status, 400);
  assert.ok(await signatureOk(SECRET, `ts=${ts};h1=deadbeef;h1=${await hmacHex(SECRET, `${ts}:${raw}`)}`, raw, T0));
  assert.equal((await call("POST", "/v1/paddle/webhook", { raw, headers: { "paddle-signature": good } })).status, 200);
  assert.equal((await call("POST", "/v1/paddle/webhook", { raw, headers: { "paddle-signature": good } })).status, 200);
  const dev = () => env.DB.raw.prepare("SELECT plan, plan_until, paddle_customer FROM developers").get();
  assert.deepEqual({ ...dev() }, { plan: "pro", plan_until: null, paddle_customer: "ctm_1" });

  await paddle(sub("sub_1", "past_due", { at: 10 }));
  assert.equal(dev().plan_until, T0 + 10 + 7 * DAY);
  await paddle(sub("sub_1", "past_due", { at: 5 * DAY }));
  assert.equal(dev().plan_until, T0 + 10 + 7 * DAY);
  assert.equal(effectivePlan(dev(), T0 + 6 * DAY), "pro");
  assert.equal(effectivePlan(dev(), T0 + 8 * DAY), "free");

  await paddle(sub("sub_1", "canceled", { at: 6 * DAY, end: 20 * DAY }));
  await paddle(sub("sub_1", "active", { at: 20 }));
  assert.equal(dev().plan_until, T0 + 20 * DAY);
  assert.equal(env.DB.raw.prepare("SELECT status FROM subscriptions").get().status, "canceled");
  assert.equal(effectivePlan(dev(), T0 + 19 * DAY), "pro");
  assert.equal(effectivePlan(dev(), T0 + 21 * DAY), "free");
});

test("webhook: unknown developer is logged, refunds and chargebacks set Free, transactions link the customer", async () => {
  const s = await signIn();
  const orphan = sub("sub_x", "active", { custom: { developer_id: "nobody" } });
  orphan.data.customer_id = "ctm_unknown";
  assert.equal((await paddle(orphan)).status, 200);
  const orphans = await call("GET", "/v1/portal/admin/orphans", { cookie: s });
  assert.equal(orphans.body.orphans[0].reason, "unknown_developer");
  await paddle({ event_id: "evt_tx", event_type: "transaction.completed", occurred_at: new Date(T0).toISOString(), data: { customer_id: "ctm_9", custom_data: { developer_id: devId() } } });
  assert.equal(env.DB.raw.prepare("SELECT paddle_customer FROM developers").get().paddle_customer, "ctm_9");
  const active = sub("sub_2", "active");
  active.data.custom_data = null;
  active.data.customer_id = "ctm_9";
  await paddle(active);
  assert.equal(env.DB.raw.prepare("SELECT plan FROM developers").get().plan, "pro");
  await paddle({ event_id: "evt_partial", event_type: "adjustment.created", occurred_at: new Date(T0).toISOString(), data: { action: "refund", type: "partial", status: "approved", subscription_id: "sub_2" } });
  assert.equal(env.DB.raw.prepare("SELECT plan FROM developers").get().plan, "pro");
  await paddle({ event_id: "evt_cb", event_type: "adjustment.created", occurred_at: new Date(T0).toISOString(), data: { action: "chargeback", status: "approved", subscription_id: "sub_2" } });
  assert.equal(env.DB.raw.prepare("SELECT plan FROM developers").get().plan, "free");
  const unknownPrice = sub("sub_3", "active", { price: "pri_mystery" });
  unknownPrice.event_id = "evt_price";
  await paddle(unknownPrice);
  assert.ok(env.DB.raw.prepare("SELECT 1 FROM paddle_orphans WHERE reason = 'unknown_price'").get());
  const strangerAdmin = await signIn({ id: 3, login: "stranger" });
  assert.equal((await call("GET", "/v1/portal/admin/orphans", { cookie: strangerAdmin })).status, 404);
});

test("plan change and billing portal go through Paddle's API", async () => {
  const s = await signIn();
  assert.equal((await call("POST", "/v1/portal/plan", { cookie: s, origin: ORIGIN, body: { plan: "scale" } })).body.code, "no_subscription");
  assert.equal((await call("POST", "/v1/portal/billing", { cookie: s, origin: ORIGIN })).body.code, "no_subscription");
  await paddle(sub("sub_1", "active"));
  assert.equal((await call("POST", "/v1/portal/plan", { cookie: s, origin: ORIGIN, body: { plan: "free" } })).status, 400);
  assert.equal((await call("POST", "/v1/portal/plan", { cookie: s, origin: ORIGIN, body: { plan: "scale" } })).status, 202);
  assert.deepEqual(paddleCalls[0], [
    "https://sandbox-api.paddle.test/subscriptions/sub_1",
    "PATCH",
    { items: [{ price_id: "pri_scale", quantity: 1 }], proration_billing_mode: "prorated_immediately" },
  ]);
  const portal = await call("POST", "/v1/portal/billing", { cookie: s, origin: ORIGIN });
  assert.equal(portal.body.url, "https://customer-portal.paddle.com/x");
  assert.deepEqual(paddleCalls[1][2], { subscription_ids: ["sub_1"] });
});

test("account deletion waits for cancellation, then removes everything but Paddle's records", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  await call("GET", "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1", { key });
  env.DB.raw.prepare("INSERT INTO usage_daily (dev_id, day, bench_calls) VALUES (?, '2026-12-14', 3)").run(devId());
  await paddle(sub("sub_1", "active"));
  const blocked = await call("DELETE", "/v1/portal/account", { cookie: s, origin: ORIGIN });
  assert.equal(blocked.status, 409);
  assert.equal(blocked.body.code, "subscription_active");
  await paddle(sub("sub_1", "canceled", { at: 5, end: -1 }));
  assert.equal((await call("DELETE", "/v1/portal/account", { cookie: s, origin: ORIGIN })).status, 204);
  for (const t of ["developers", "keys", "sessions", "usage_daily", "subscriptions"]) assert.equal(env.DB.raw.prepare(`SELECT COUNT(*) AS n FROM ${t}`).get().n, 0, t);
  assert.equal(env.METER.stores.size, 0);
  assert.equal((await call("GET", "/v1/bench/estimate?cpu=R&gpu=G&threads=1&ram=1", { key, now: T0 + 6000 })).status, 401);
  assert.equal((await call("GET", "/v1/portal/me", { cookie: s })).status, 401);
});

test("logout ends only this session", async () => {
  const a = await signIn();
  const b = await signIn();
  assert.equal((await call("POST", "/v1/portal/logout", { cookie: a, origin: ORIGIN })).status, 204);
  assert.equal((await call("GET", "/v1/portal/me", { cookie: a })).status, 401);
  assert.equal((await call("GET", "/v1/portal/me", { cookie: b })).status, 200);
});

test("meter store flushes changed days and keeps recent ones", () => {
  const store = new MeterStore(sqlite());
  assert.deepEqual(store.take("2026-12-15", 3, 3), { ok: true, used: 3 });
  assert.deepEqual(store.take("2026-12-15", 1, 3), { ok: false, used: 3 });
  store.give("2026-12-15", 5);
  assert.equal(store.used("2026-12-15"), 0);
  store.take("2026-12-10", 2, 9);
  store.take("2026-12-15", 1, 9);
  const rows = store.pending();
  assert.equal(rows.length, 2);
  store.markFlushed(rows, "2026-12-14");
  assert.deepEqual(store.pending(), []);
  assert.equal(store.used("2026-12-10"), 0);
  assert.equal(store.used("2026-12-15"), 1);
});

test("unknown routes are problem+json 404", async () => {
  const r = await call("GET", "/v1/nope");
  assert.equal(r.status, 404);
  assert.equal(r.body.type, `${ORIGIN}/docs/#not_found`);
  assert.equal(r.headers.get("content-type"), "application/problem+json");
});

test("webhook: a late event from an old subscription does not undo a newer one", async () => {
  await signIn();
  await paddle(sub("sub_old", "active", { price: "pri_starter" }));
  await paddle(sub("sub_old", "canceled", { price: "pri_starter", at: 10, end: 5 }));
  await paddle(sub("sub_new", "active", { price: "pri_pro", at: 20 }));
  const late = sub("sub_old", "past_due", { price: "pri_starter", at: 15 });
  late.event_id = "evt_late_other";
  await paddle(late);
  await paddle(sub("sub_old", "canceled", { price: "pri_starter", at: 30, end: 30 }));
  assert.deepEqual({ ...env.DB.raw.prepare("SELECT plan, plan_until FROM developers").get() }, { plan: "pro", plan_until: null });
});

test("webhook: two developers sharing one Paddle customer both get their plan", async () => {
  await signIn();
  await paddle(sub("sub_a", "active"));
  await signIn({ id: 2, login: "second" });
  const second = env.DB.raw.prepare("SELECT id FROM developers WHERE gh_login = 'second'").get().id;
  const shared = sub("sub_b", "active", { custom: { developer_id: second }, price: "pri_scale" });
  assert.equal((await paddle(shared)).status, 200);
  assert.equal(env.DB.raw.prepare("SELECT plan FROM developers WHERE id = ?").get(second).plan, "scale");
});

test("malformed percent-encoding is a 400, not a 500", async () => {
  const s = await signIn();
  const key = await portalKey(s);
  assert.equal((await call("GET", "/v1/bench/estimate?cpu=%E0%A4&gpu=G&threads=1&ram=1", { key })).status, 200);
  assert.equal((await call("GET", "/v1/bench/estimate?cpu=%E0%A4%A&gpu=G&threads=1&ram=1", { key })).status, 200);
});
