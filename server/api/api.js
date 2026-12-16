import { newKey, wellFormed, displayOf } from "./keys.js";
import { applyEvent, signatureOk, effectivePlan, equalText } from "./paddle.js";

const SECOND = 1000;
const DAY = 86_400_000;
const SESSION_MS = 30 * DAY;
const OAUTH_MS = 10 * 60 * SECOND;
const KEY_CACHE_MS = 5 * SECOND;
const KEY_CACHE_MAX = 10_000;
const MAX_KEYS = 5;
const MAX_BATCH = 100;
const MAX_PAGE = 100;
const MAX_TEXT = 128;
const MAX_NAME = 40;
const BODY_MAX = 64 * 1024;
const WEBHOOK_MAX = 256 * 1024;
const BURST = { limit: 100, window: 10 };
const SESSION_COOKIE = "__Host-roalt_session";
const OAUTH_COOKIE = "__Host-roalt_oauth";
const TOKEN = /^[A-Za-z0-9_-]{43}$/;
const DISPLAY = /^roalt_[0-9A-Za-z]{8}$/;
const RESULT_ID = /^[a-z2-7]{16}$/;
const ESTIMATE_FIELDS = ["preset", "cpu", "gpu", "threads", "ram", "vram", "integrated"];
const RESULTS_FIELDS = ["preset", "sort", "cpu", "gpu", "ram", "page"];
const KEY_PARAMS = ["key", "api_key", "apikey", "access_token", "token"];
const LIVE_SUBSCRIPTION = ["active", "trialing", "past_due", "paused"];
const GITHUB_AUTHORIZE = "https://github.com/login/oauth/authorize";
const GITHUB_TOKEN = "https://github.com/login/oauth/access_token";
const GITHUB_API = "https://api.github.com";

const TITLES = {
  bad_request: "The request is malformed",
  bad_origin: "Cross-site request refused",
  bad_signature: "Webhook signature is invalid",
  bad_state: "Sign-in state does not match",
  bad_code: "GitHub refused the sign-in code",
  invalid_key: "The API key is invalid",
  revoked_key: "The API key was revoked",
  key_in_url: "API keys go in the Authorization header, never in the URL",
  key_limit: "A developer can hold 5 active keys",
  no_verified_email: "Your GitHub account has no verified primary email",
  github_unavailable: "GitHub is not answering",
  paddle_unavailable: "Paddle is not answering",
  not_found: "Not found",
  no_subscription: "There is no subscription to change",
  subscription_active: "Cancel the subscription in the billing portal first",
  quota_exceeded: "The daily quota is used up",
  rate_limited: "Too many requests",
  signed_out: "Sign in first",
  too_large: "The body is too large",
  upstream_busy: "The data service is busy, nothing was charged",
  internal: "Internal error",
};

class Problem extends Error {
  constructor(status, code, headers = {}, extra = {}) {
    super(code);
    this.status = status;
    this.code = code;
    this.headers = headers;
    this.extra = extra;
  }
}

const fail = (status, code, headers, extra) => {
  throw new Problem(status, code, headers, extra);
};

const utf8 = new TextEncoder();

function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

const randomToken = () => b64url(crypto.getRandomValues(new Uint8Array(32)));

async function sha256(text) {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", utf8.encode(text)));
}

const sha256hex = async (text) => Array.from(await sha256(text), (b) => b.toString(16).padStart(2, "0")).join("");

function json(status, body, headers = {}) {
  return new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store", ...headers },
  });
}

function problem(error, origin) {
  return new Response(
    JSON.stringify({ type: `${origin}/docs/#${error.code}`, title: TITLES[error.code] ?? error.code, status: error.status, code: error.code, ...error.extra }),
    { status: error.status, headers: { "content-type": "application/problem+json", "cache-control": "no-store", ...error.headers } },
  );
}

function cookie(request, name) {
  for (const part of (request.headers.get("cookie") ?? "").split(";")) {
    const at = part.indexOf("=");
    if (at > 0 && part.slice(0, at).trim() === name) return part.slice(at + 1).trim();
  }
  return "";
}

const setCookie = (name, value, maxAgeS) => `${name}=${value}; Path=/; Max-Age=${maxAgeS}; HttpOnly; Secure; SameSite=Lax`;

async function readJson(request, max) {
  const text = await request.text();
  if (utf8.encode(text).length > max) fail(413, "too_large");
  try {
    const value = JSON.parse(text);
    if (value && typeof value === "object" && !Array.isArray(value)) return value;
  } catch {}
  fail(400, "bad_request");
}

const dayOf = (now) => new Date(now).toISOString().slice(0, 10);
const secondsToMidnight = (now) => Math.ceil((DAY - (now % DAY)) / SECOND);

function limitHeaders(limit, used, now) {
  return {
    "ratelimit-policy": `"daily";q=${limit};w=86400, "burst";q=${BURST.limit};w=${BURST.window}`,
    ratelimit: `"daily";r=${Math.max(0, limit - used)};t=${secondsToMidnight(now)}`,
  };
}

function plans(env) {
  return typeof env.PLANS === "string" ? JSON.parse(env.PLANS) : env.PLANS;
}

const meterOf = (env, devId) => env.METER.get(env.METER.idFromName(devId));

const keyCache = new Map();

export function forgetKeyCache() {
  keyCache.clear();
}

async function keyRow(env, hash, now) {
  const hit = keyCache.get(hash);
  if (hit && now - hit.at < KEY_CACHE_MS) return hit.row;
  const row = await env.DB.prepare(
    "SELECT k.dev_id, k.revoked_at, d.plan, d.plan_until FROM keys k JOIN developers d ON d.id = k.dev_id WHERE k.hash = ?",
  )
    .bind(hash)
    .first();
  if (keyCache.size >= KEY_CACHE_MAX) keyCache.clear();
  keyCache.set(hash, { at: now, row });
  return row;
}

function refuseKeyInUrl(url) {
  if (KEY_PARAMS.some((k) => url.searchParams.has(k)) || [...url.searchParams.values()].some((v) => /roalt_[0-9A-Za-z]{16}/.test(v))) fail(400, "key_in_url");
}

async function authKey(request, env, now) {
  const header = request.headers.get("authorization") ?? "";
  const key = header.startsWith("Bearer ") ? header.slice(7).trim() : "";
  if (!wellFormed(key)) fail(401, "invalid_key");
  const hash = await sha256hex(key);
  const row = await keyRow(env, hash, now);
  if (!row) fail(401, "invalid_key");
  if (row.revoked_at !== null) fail(401, "revoked_key");
  return { hash, ...row };
}

function canonical(source, fields) {
  const out = new URLSearchParams();
  for (const name of fields) {
    const value = source[name] ?? null;
    if (value === null || value === undefined || value === "") continue;
    const text = String(value);
    if (text.length > MAX_TEXT || typeof value === "object") fail(400, "bad_request");
    out.set(name, text);
  }
  return out.toString();
}

const fromParams = (params, fields) => canonical(Object.fromEntries(fields.filter((f) => params.has(f)).map((f) => [f, params.get(f)])), fields);

function estimateQuery(source) {
  const query = canonical(source, ESTIMATE_FIELDS);
  const p = new URLSearchParams(query);
  if (!p.get("cpu") || !p.get("gpu") || !(Number(p.get("threads")) > 0) || !(Number(p.get("ram")) > 0)) fail(400, "bad_request");
  return query;
}

const UPSTREAM = { bad_request: [400, "bad_request"], no_result: [404, "not_found"] };

async function metered(request, env, ctx, now, cost, work) {
  const key = await authKey(request, env, now);
  const burst = await env.KEY_LIMIT.limit({ key: key.hash });
  if (!burst.success) fail(429, "rate_limited", { "retry-after": String(BURST.window), ratelimit: `"burst";r=0;t=${BURST.window}` });
  const limit = plans(env)[effectivePlan(key, now)].bench_day;
  const day = dayOf(now);
  const meter = meterOf(env, key.dev_id);
  let taken;
  try {
    taken = await meter.take(key.dev_id, day, cost, limit);
  } catch {
    fail(503, "upstream_busy", { "retry-after": "5" });
  }
  const headers = limitHeaders(limit, taken.used, now);
  if (!taken.ok) fail(429, "quota_exceeded", { ...headers, "retry-after": String(secondsToMidnight(now)) });
  try {
    return json(200, await work(), headers);
  } catch (error) {
    ctx.waitUntil(Promise.resolve(meter.give(day, cost)).catch(() => {}));
    const known = UPSTREAM[error?.message];
    if (known) fail(known[0], known[1], limitHeaders(limit, taken.used - cost, now));
    fail(503, "upstream_busy", { ...limitHeaders(limit, taken.used - cost, now), "retry-after": "5" });
  }
}

async function bench(request, env, ctx, now, url, path) {
  refuseKeyInUrl(url);
  const method = request.method;
  if (method === "GET" && path === "/v1/bench/estimate") {
    const query = estimateQuery(Object.fromEntries(url.searchParams));
    return metered(request, env, ctx, now, 1, () => env.BENCH.estimate(query));
  }
  if (method === "POST" && path === "/v1/bench/estimates") {
    await authKey(request, env, now);
    const body = await readJson(request, BODY_MAX);
    const list = body.queries;
    if (!Array.isArray(list) || list.length < 1 || list.length > MAX_BATCH) fail(400, "bad_request");
    const queries = list.map((q) => (q && typeof q === "object" && !Array.isArray(q) ? estimateQuery(q) : fail(400, "bad_request")));
    return metered(request, env, ctx, now, queries.length, async () => ({ estimates: await env.BENCH.estimates(queries) }));
  }
  if (method === "GET" && path === "/v1/bench/results") {
    const perPage = url.searchParams.has("per_page") ? Number(url.searchParams.get("per_page")) : MAX_PAGE;
    if (!Number.isInteger(perPage) || perPage < 1 || perPage > MAX_PAGE) fail(400, "bad_request");
    const query = fromParams(url.searchParams, RESULTS_FIELDS);
    return metered(request, env, ctx, now, 1, () => env.BENCH.hall(query, perPage));
  }
  const one = /^\/v1\/bench\/results\/([^/]+)$/.exec(path);
  if (method === "GET" && one) {
    if (!RESULT_ID.test(one[1])) fail(404, "not_found");
    return metered(request, env, ctx, now, 1, () => env.BENCH.card(one[1]));
  }
  fail(404, "not_found");
}

async function githubJson(url, init) {
  let r;
  try {
    r = await fetch(url, init);
  } catch {
    fail(503, "github_unavailable");
  }
  if (r.status >= 500) fail(503, "github_unavailable");
  return { ok: r.ok, body: await r.json().catch(() => null) };
}

async function oauthStart(env, url) {
  const state = randomToken();
  const verifier = randomToken();
  const target = new URL(GITHUB_AUTHORIZE);
  target.searchParams.set("client_id", env.GITHUB_CLIENT_ID);
  target.searchParams.set("redirect_uri", `${url.origin}/v1/auth/github/callback`);
  target.searchParams.set("scope", "user:email");
  target.searchParams.set("state", state);
  target.searchParams.set("code_challenge", b64url(await sha256(verifier)));
  target.searchParams.set("code_challenge_method", "S256");
  target.searchParams.set("allow_signup", "true");
  return new Response(null, {
    status: 302,
    headers: { location: target.toString(), "set-cookie": setCookie(OAUTH_COOKIE, `${state}.${verifier}`, OAUTH_MS / SECOND), "cache-control": "no-store" },
  });
}

async function oauthCallback(request, env, url, now) {
  const clearOauth = setCookie(OAUTH_COOKIE, "", 0);
  if (url.searchParams.get("error")) return new Response(null, { status: 303, headers: { location: "/portal/", "set-cookie": clearOauth } });
  const [state, verifier] = cookie(request, OAUTH_COOKIE).split(".");
  const sent = url.searchParams.get("state") ?? "";
  const code = url.searchParams.get("code") ?? "";
  if (!TOKEN.test(state ?? "") || !TOKEN.test(verifier ?? "") || !equalText(state, sent)) fail(400, "bad_state", { "set-cookie": clearOauth });
  if (!/^[\x21-\x7e]{1,512}$/.test(code)) fail(400, "bad_code", { "set-cookie": clearOauth });
  const token = await githubJson(GITHUB_TOKEN, {
    method: "POST",
    headers: { accept: "application/json", "content-type": "application/json" },
    body: JSON.stringify({
      client_id: env.GITHUB_CLIENT_ID,
      client_secret: env.GITHUB_CLIENT_SECRET,
      code,
      redirect_uri: `${url.origin}/v1/auth/github/callback`,
      code_verifier: verifier,
    }),
  });
  const access = token.body?.access_token;
  if (typeof access !== "string" || !access) fail(400, "bad_code", { "set-cookie": clearOauth });
  const headers = { authorization: `Bearer ${access}`, accept: "application/vnd.github+json", "user-agent": "roalt-api", "x-github-api-version": "2022-11-28" };
  const user = await githubJson(`${GITHUB_API}/user`, { headers });
  const emails = await githubJson(`${GITHUB_API}/user/emails`, { headers });
  if (!user.ok || !Number.isSafeInteger(user.body?.id) || typeof user.body?.login !== "string") fail(400, "bad_code", { "set-cookie": clearOauth });
  const email = Array.isArray(emails.body) ? emails.body.find((e) => e?.primary && e?.verified && typeof e.email === "string")?.email : undefined;
  if (!email) fail(403, "no_verified_email", { "set-cookie": clearOauth });
  const dev = await env.DB.prepare(
    "INSERT INTO developers (id, gh_id, gh_login, email, created_at) VALUES (?, ?, ?, ?, ?) ON CONFLICT (gh_id) DO UPDATE SET gh_login = excluded.gh_login, email = excluded.email RETURNING id",
  )
    .bind(crypto.randomUUID(), user.body.id, user.body.login, email, now)
    .first();
  const session = randomToken();
  await env.DB.batch([
    env.DB.prepare("DELETE FROM sessions WHERE dev_id = ? AND exp <= ?").bind(dev.id, now),
    env.DB.prepare("INSERT INTO sessions (hash, dev_id, exp) VALUES (?, ?, ?)").bind(await sha256hex(session), dev.id, now + SESSION_MS),
  ]);
  const out = new Headers({ location: "/portal/", "cache-control": "no-store" });
  out.append("set-cookie", clearOauth);
  out.append("set-cookie", setCookie(SESSION_COOKIE, session, SESSION_MS / SECOND));
  return new Response(null, { status: 303, headers: out });
}

async function signedIn(request, env, now) {
  const token = cookie(request, SESSION_COOKIE);
  if (!TOKEN.test(token)) fail(401, "signed_out");
  const hash = await sha256hex(token);
  const dev = await env.DB.prepare("SELECT d.* FROM sessions s JOIN developers d ON d.id = s.dev_id WHERE s.hash = ? AND s.exp > ?").bind(hash, now).first();
  if (!dev) fail(401, "signed_out");
  return { dev, hash };
}

function sameOrigin(request, url) {
  if (request.headers.get("origin") !== url.origin) fail(403, "bad_origin");
}

async function liveSubscription(env, devId) {
  return env.DB.prepare(
    `SELECT paddle_sub, status, price_id, period_end FROM subscriptions WHERE dev_id = ? AND status IN (${LIVE_SUBSCRIPTION.map(() => "?").join(", ")}) ORDER BY occurred_at DESC LIMIT 1`,
  )
    .bind(devId, ...LIVE_SUBSCRIPTION)
    .first();
}

async function paddleApi(env, path, init) {
  let r;
  try {
    r = await fetch(`${env.PADDLE_API}${path}`, {
      ...init,
      headers: { authorization: `Bearer ${env.PADDLE_API_KEY}`, "content-type": "application/json", accept: "application/json" },
    });
  } catch {
    fail(503, "paddle_unavailable");
  }
  if (!r.ok) fail(503, "paddle_unavailable");
  return r.json();
}

async function me(env, dev, now) {
  const all = plans(env);
  const plan = effectivePlan(dev, now);
  const [keys, history, sub, today] = await Promise.all([
    env.DB.prepare("SELECT display, name, created_at, revoked_at FROM keys WHERE dev_id = ? ORDER BY created_at DESC").bind(dev.id).all(),
    env.DB.prepare("SELECT day, bench_calls FROM usage_daily WHERE dev_id = ? AND day >= ? ORDER BY day").bind(dev.id, dayOf(now - 30 * DAY)).all(),
    liveSubscription(env, dev.id),
    meterOf(env, dev.id)
      .used(dayOf(now))
      .catch(() => null),
  ]);
  return {
    login: dev.gh_login,
    email: dev.email,
    plan,
    planUntil: plan === "free" || dev.plan_until === null ? null : new Date(dev.plan_until).toISOString(),
    limits: { benchPerDay: all[plan].bench_day, pcs: all[plan].pcs },
    today,
    history: history.results,
    keys: keys.results.map((k) => ({ id: k.display, name: k.name, createdAt: new Date(k.created_at).toISOString(), revokedAt: k.revoked_at === null ? null : new Date(k.revoked_at).toISOString() })),
    subscription: sub ? { status: sub.status, periodEnd: sub.period_end === null ? null : new Date(sub.period_end).toISOString() } : null,
    plans: Object.fromEntries(Object.entries(all).map(([name, p]) => [name, { benchPerDay: p.bench_day, pcs: p.pcs, eur: p.eur ?? 0, price: p.price ?? null }])),
    paddle: { environment: env.PADDLE_ENV, token: env.PADDLE_CLIENT_TOKEN, developerId: dev.id },
  };
}

async function createKey(env, devId, name, now) {
  const key = newKey();
  const result = await env.DB.prepare(
    "INSERT INTO keys (hash, dev_id, display, name, created_at) SELECT ?, ?, ?, ?, ? WHERE (SELECT COUNT(*) FROM keys WHERE dev_id = ? AND revoked_at IS NULL) < ?",
  )
    .bind(await sha256hex(key), devId, displayOf(key), name, now, devId, MAX_KEYS)
    .run();
  if (!result.meta.changes) fail(409, "key_limit");
  return key;
}

function keyName(value) {
  const name = typeof value === "string" ? value.trim() : "";
  if (!name || name.length > MAX_NAME || /[\u0000-\u001f\u007f]/.test(name)) fail(400, "bad_request");
  return name;
}

async function revokeKey(env, devId, display, now) {
  const result = await env.DB.prepare("UPDATE keys SET revoked_at = ? WHERE dev_id = ? AND display = ? AND revoked_at IS NULL").bind(now, devId, display).run();
  if (!result.meta.changes) fail(404, "not_found");
  forgetKeyCache();
}

async function portal(request, env, now, url, path) {
  const method = request.method;
  if (method !== "GET") sameOrigin(request, url);
  const { dev, hash } = await signedIn(request, env, now);
  if (method === "GET" && path === "/v1/portal/me") return json(200, await me(env, dev, now));
  if (method === "POST" && path === "/v1/portal/logout") {
    await env.DB.prepare("DELETE FROM sessions WHERE hash = ?").bind(hash).run();
    return new Response(null, { status: 204, headers: { "set-cookie": setCookie(SESSION_COOKIE, "", 0) } });
  }
  if (method === "POST" && path === "/v1/portal/keys") {
    const body = await readJson(request, BODY_MAX);
    const key = await createKey(env, dev.id, keyName(body.name), now);
    return json(201, { key, id: displayOf(key) });
  }
  const keyPath = /^\/v1\/portal\/keys\/([^/]+)(\/rotate)?$/.exec(path);
  if (keyPath && DISPLAY.test(keyPath[1])) {
    const display = keyPath[1];
    if (method === "DELETE" && !keyPath[2]) {
      await revokeKey(env, dev.id, display, now);
      return new Response(null, { status: 204 });
    }
    if (method === "POST" && keyPath[2]) {
      const old = await env.DB.prepare("SELECT name FROM keys WHERE dev_id = ? AND display = ? AND revoked_at IS NULL").bind(dev.id, display).first();
      if (!old) fail(404, "not_found");
      await revokeKey(env, dev.id, display, now);
      const key = await createKey(env, dev.id, old.name, now);
      return json(201, { key, id: displayOf(key) });
    }
  }
  if (method === "POST" && path === "/v1/portal/plan") {
    const body = await readJson(request, BODY_MAX);
    const target = plans(env)[body.plan];
    if (!target?.price) fail(400, "bad_request");
    const sub = await liveSubscription(env, dev.id);
    if (!sub) fail(409, "no_subscription");
    await paddleApi(env, `/subscriptions/${encodeURIComponent(sub.paddle_sub)}`, {
      method: "PATCH",
      body: JSON.stringify({ items: [{ price_id: target.price, quantity: 1 }], proration_billing_mode: "prorated_immediately" }),
    });
    return json(202, { plan: body.plan });
  }
  if (method === "POST" && path === "/v1/portal/billing") {
    if (!dev.paddle_customer) fail(409, "no_subscription");
    const sub = await liveSubscription(env, dev.id);
    const answer = await paddleApi(env, `/customers/${encodeURIComponent(dev.paddle_customer)}/portal-sessions`, {
      method: "POST",
      body: JSON.stringify(sub ? { subscription_ids: [sub.paddle_sub] } : {}),
    });
    const link = answer?.data?.urls?.general?.overview;
    if (typeof link !== "string" || !link.startsWith("https://")) fail(503, "paddle_unavailable");
    return json(200, { url: link });
  }
  if (method === "DELETE" && path === "/v1/portal/account") {
    if (await liveSubscription(env, dev.id)) fail(409, "subscription_active", {}, { billing: true });
    await env.DB.batch(
      ["keys", "sessions", "usage_daily", "subscriptions"].map((t) => env.DB.prepare(`DELETE FROM ${t} WHERE dev_id = ?`).bind(dev.id)).concat(env.DB.prepare("DELETE FROM developers WHERE id = ?").bind(dev.id)),
    );
    forgetKeyCache();
    await meterOf(env, dev.id)
      .forget()
      .catch(() => {});
    return new Response(null, { status: 204, headers: { "set-cookie": setCookie(SESSION_COOKIE, "", 0) } });
  }
  if (method === "GET" && path === "/v1/portal/admin/orphans") {
    if (!String(env.ADMIN_GH_IDS ?? "").split(",").includes(String(dev.gh_id))) fail(404, "not_found");
    return json(200, { orphans: (await env.DB.prepare("SELECT * FROM paddle_orphans ORDER BY occurred_at DESC LIMIT 200").all()).results });
  }
  fail(404, "not_found");
}

async function webhook(request, env, now) {
  const raw = await request.text();
  if (utf8.encode(raw).length > WEBHOOK_MAX) fail(413, "too_large");
  if (!(await signatureOk(env.PADDLE_WEBHOOK_SECRET, request.headers.get("paddle-signature"), raw, now))) fail(400, "bad_signature");
  let event;
  try {
    event = JSON.parse(raw);
  } catch {
    fail(400, "bad_request");
  }
  if (typeof event?.event_id !== "string" || !event.event_id) fail(400, "bad_request");
  await applyEvent(env, event, now);
  forgetKeyCache();
  return json(200, { ok: true });
}

export async function cleanup(env, now) {
  await env.DB.prepare("DELETE FROM sessions WHERE exp <= ?").bind(now).run();
}

export async function handle(request, env, ctx, now) {
  const url = new URL(request.url);
  const path = url.pathname;
  try {
    if (path.startsWith("/v1/bench/")) return await bench(request, env, ctx, now, url, path);
    if (path.startsWith("/v1/portal/")) return await portal(request, env, now, url, path);
    if (request.method === "GET" && path === "/v1/auth/github") return await oauthStart(env, url);
    if (request.method === "GET" && path === "/v1/auth/github/callback") return await oauthCallback(request, env, url, now);
    if (request.method === "POST" && path === "/v1/paddle/webhook") return await webhook(request, env, now);
    fail(404, "not_found");
  } catch (error) {
    if (error instanceof Problem) return problem(error, url.origin);
    console.error(error);
    return problem(new Problem(500, "internal"), url.origin);
  }
}
