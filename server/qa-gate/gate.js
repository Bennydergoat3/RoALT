const ISSUER = "https://apis.roblox.com/oauth/";
const TOKEN_URL = "https://apis.roblox.com/oauth/v1/token";
const REVOKE_URL = "https://apis.roblox.com/oauth/v1/token/revoke";
const CERTS_URL = "https://apis.roblox.com/oauth/v1/certs";
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const VERDICT_FRESH_MS = 10 * MINUTE;
const VERDICT_STALE_MS = HOUR;
const SESSION_IDLE_MS = 30 * 24 * HOUR;
const LEASE_S = 72 * 60 * 60;
const LOGIN_WINDOW_MS = 10 * MINUTE;
const LOGINS_PER_WINDOW = 10;
const ALL_LOGINS_PER_WINDOW = 60;
const CODE_LASTS_MS = 15 * MINUTE;
const CODE_WORDS = 5;
const WORDS =
  (
    "apple river cloud maple stone tiger piano lemon ocean panda candle garden window rocket basket button castle copper cotton desert dragon eagle falcon feather forest galaxy ginger guitar hammer harbor honey island " +
    "jacket jungle kettle ladder lantern marble meadow melon mirror mitten mountain muffin needle nickel orange otter paper parrot pebble pencil pepper planet pocket pumpkin rabbit ribbon saddle salmon silver spoon sunset turtle"
  ).split(" ");
const JWKS_TTL_MS = HOUR;
const JWKS_REFETCH_MS = MINUTE;

const CODE = /^[\x21-\x7e]{1,1024}$/;
const VERIFIER = /^[A-Za-z0-9._~-]{43,128}$/;
const NONCE = /^[A-Za-z0-9_-]{16,128}$/;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;
const TOKEN = /^[A-Za-z0-9_-]{43}$/;
const USER_ID = /^[1-9][0-9]{0,18}$/;
const QA_VERSION = /^\d{1,9}\.\d{1,9}\.\d{1,9}-qa\.\d{1,9}$/;
const DOWNLOAD = /^\/v1\/download\/(RoALT-Setup-(\d{1,9}\.\d{1,9}\.\d{1,9}-qa\.\d{1,9})\.exe(\.sig)?)$/;

const fits = (re, v) => typeof v === "string" && re.test(v);
const utf8 = new TextEncoder();
const text = new TextDecoder();

class Refusal extends Error {
  constructor(status, code) {
    super(code);
    this.status = status;
    this.code = code;
  }
}

const badRequest = () => new Refusal(400, "bad_request");
const badToken = () => new Refusal(401, "bad_token");
const notQa = () => new Refusal(403, "not_qa");
const codeMissing = () => new Refusal(409, "code_missing");
const codeExpired = () => new Refusal(410, "code_expired");
const unavailable = () => new Refusal(503, "unavailable");

function robloxFailed(url, status, body) {
  const why = `${body?.error ?? body?.code ?? ""} ${body?.message ?? body?.errors?.[0]?.message ?? ""}`.trim().slice(0, 300);
  console.warn("qa-gate: Roblox failed", new URL(url).pathname, status, why);
  return new Refusal(502, "roblox_unavailable");
}

function json(status, body) {
  return new Response(body === null ? null : JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store" },
  });
}

export function b64url(bytes) {
  let s = "";
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

export function fromB64url(s) {
  return Uint8Array.from(atob(s.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));
}

async function robloxJson(url, init) {
  try {
    const r = await fetch(url, init);
    if (r.ok) return { status: r.status, ok: true, body: await r.json() };
    const raw = await r.text().catch(() => "");
    try {
      return { status: r.status, ok: false, body: JSON.parse(raw) };
    } catch {
      return { status: r.status, ok: false, body: { message: `${r.headers.get("content-type") ?? "no type"}: ${raw}` } };
    }
  } catch (e) {
    throw robloxFailed(url, "no answer", { error: e?.name });
  }
}

async function sha256hex(s) {
  const d = new Uint8Array(await crypto.subtle.digest("SHA-256", utf8.encode(s)));
  return Array.from(d, (b) => b.toString(16).padStart(2, "0")).join("");
}

const ECDSA = { name: "ECDSA", namedCurve: "P-256" };
const ES256 = { name: "ECDSA", hash: "SHA-256" };

let jwks = { at: 0, keys: new Map() };

async function robloxKey(kid, now) {
  const stale = now - jwks.at > JWKS_TTL_MS;
  if (!stale && jwks.keys.has(kid)) return jwks.keys.get(kid);
  if (!stale && now - jwks.at < JWKS_REFETCH_MS) throw badToken();
  const r = await robloxJson(CERTS_URL);
  if (!r.ok) throw robloxFailed(CERTS_URL, r.status, r.body);
  const keys = new Map();
  for (const k of r.body.keys ?? []) {
    if (k.kty !== "EC" || k.crv !== "P-256" || typeof k.kid !== "string") continue;
    keys.set(k.kid, await crypto.subtle.importKey("jwk", { kty: k.kty, crv: k.crv, x: k.x, y: k.y }, ECDSA, false, ["verify"]));
  }
  jwks = { at: now, keys };
  if (!keys.has(kid)) throw badToken();
  return keys.get(kid);
}

export async function verifyIdToken(idToken, env, nonce, now) {
  const parts = typeof idToken === "string" ? idToken.split(".") : [];
  if (parts.length !== 3) throw badToken();
  let header, claims, sig;
  try {
    header = JSON.parse(text.decode(fromB64url(parts[0])));
    claims = JSON.parse(text.decode(fromB64url(parts[1])));
    sig = fromB64url(parts[2]);
  } catch {
    throw badToken();
  }
  if (header.alg !== "ES256" || typeof header.kid !== "string") throw badToken();
  const key = await robloxKey(header.kid, now);
  if (!(await crypto.subtle.verify(ES256, key, sig, utf8.encode(`${parts[0]}.${parts[1]}`)))) throw badToken();
  const aud = Array.isArray(claims.aud) ? claims.aud : [claims.aud];
  if (
    claims.iss !== ISSUER ||
    !aud.includes(env.ROBLOX_CLIENT_ID) ||
    !(typeof claims.exp === "number" && claims.exp * 1000 > now) ||
    claims.nonce !== nonce ||
    !fits(USER_ID, claims.sub)
  ) {
    throw badToken();
  }
  const name = [claims.preferred_username, claims.name].find((n) => typeof n === "string" && n.length > 0 && n.length <= 64);
  return { user: claims.sub, name: name ?? claims.sub };
}

async function membership(env, user) {
  try {
    return await cloudMembership(env, user);
  } catch {
    return publicMembership(env, user);
  }
}

async function publicMembership(env, user) {
  const url = `https://groups.roblox.com/v2/users/${user}/groups/roles`;
  const r = await robloxJson(url);
  if (!r.ok) throw robloxFailed(url, r.status, r.body);
  return (r.body.data ?? []).some((g) => String(g.group?.id) === env.GROUP_ID && String(g.role?.id) === env.QA_ROLE_ID);
}

async function cloudUser(env, user) {
  const url = `https://apis.roblox.com/cloud/v2/users/${user}`;
  const r = await robloxJson(url, { headers: { "x-api-key": env.ROBLOX_API_KEY } });
  if (!r.ok) throw robloxFailed(url, r.status, r.body);
  const { name, about } = r.body ?? {};
  return { name: typeof name === "string" && name ? name.slice(0, 64) : user, about: typeof about === "string" ? about : "" };
}

async function cloudMembership(env, user) {
  const filter = encodeURIComponent(`user == 'users/${user}'`);
  const url = `https://apis.roblox.com/cloud/v2/groups/${env.GROUP_ID}/memberships?maxPageSize=10&filter=${filter}`;
  const r = await robloxJson(url, { headers: { "x-api-key": env.ROBLOX_API_KEY } });
  if (!r.ok) throw robloxFailed(url, r.status, r.body);
  const want = `groups/${env.GROUP_ID}/roles/${env.QA_ROLE_ID}`;
  return (r.body.groupMemberships ?? []).some((m) => m.user === `users/${user}` && [...(m.roles ?? []), m.role].includes(want));
}

async function isQa(env, store, user, now) {
  const allowed = String(env.ALLOW_USER_IDS ?? "").split(",").map((s) => s.trim());
  if (allowed.includes(user)) return true;
  const cached = await store.verdict(user);
  if (cached && now - cached.at < VERDICT_FRESH_MS) return cached.ok === 1;
  try {
    const ok = await membership(env, user);
    await store.setVerdict(user, ok, now);
    return ok;
  } catch (e) {
    if (cached && now - cached.at < VERDICT_STALE_MS) return cached.ok === 1;
    throw e;
  }
}

async function exchange(env, code, verifier) {
  const r = await robloxJson(TOKEN_URL, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({
      grant_type: "authorization_code",
      code,
      code_verifier: verifier,
      redirect_uri: env.REDIRECT_URI,
      client_id: env.ROBLOX_CLIENT_ID,
      client_secret: env.ROBLOX_CLIENT_SECRET,
    }),
  });
  if (r.status === 400 || r.status === 401) {
    console.warn("qa-gate: Roblox refused the code", r.status, String(r.body?.error ?? "").slice(0, 64));
    throw new Refusal(400, "bad_code");
  }
  if (!r.ok) throw robloxFailed(TOKEN_URL, r.status, r.body);
  return r.body;
}

function revoke(env, token) {
  return fetch(REVOKE_URL, {
    method: "POST",
    headers: { "content-type": "application/x-www-form-urlencoded" },
    body: new URLSearchParams({ token, client_id: env.ROBLOX_CLIENT_ID, client_secret: env.ROBLOX_CLIENT_SECRET }),
  }).catch(() => {});
}

let leaseKey = { jwk: null, key: null };

async function signLease(env, payload) {
  if (leaseKey.jwk !== env.LEASE_PRIVATE_JWK) {
    leaseKey = { jwk: env.LEASE_PRIVATE_JWK, key: await crypto.subtle.importKey("jwk", JSON.parse(env.LEASE_PRIVATE_JWK), ECDSA, false, ["sign"]) };
  }
  const body = b64url(utf8.encode(JSON.stringify(payload)));
  const sig = new Uint8Array(await crypto.subtle.sign(ES256, leaseKey.key, utf8.encode(body)));
  return `${body}.${b64url(sig)}`;
}

async function readLatest(env) {
  const obj = await env.BUCKET.get("qa/latest.json");
  if (!obj) return null;
  try {
    const { version, notes, size, sha256 } = await obj.json();
    if (!fits(QA_VERSION, version) || !Number.isSafeInteger(size) || size <= 0 || !fits(/^[0-9a-f]{64}$/, sha256)) return null;
    return { version, notes: typeof notes === "string" ? notes.slice(0, 4000) : "", size, sha256 };
  } catch {
    return null;
  }
}

function bearer(request) {
  const m = /^Bearer (\S+)$/.exec(request.headers.get("authorization") ?? "");
  return m && TOKEN.test(m[1]) ? m[1] : null;
}

async function authed(request, env, store, now) {
  const token = bearer(request);
  if (!token) throw badToken();
  const s = await store.session(await sha256hex(token), now, SESSION_IDLE_MS);
  if (!s) throw badToken();
  if (!(await isQa(env, store, s.user, now))) {
    await store.endUser(s.user);
    throw notQa();
  }
  return s;
}

export function limitKey(ip) {
  if (!ip.includes(":")) return ip;
  const [head, tail] = ip.toLowerCase().split("::");
  const front = head ? head.split(":") : [];
  const back = tail ? tail.split(":") : [];
  const groups = tail === undefined ? front : [...front, ...Array(Math.max(0, 8 - front.length - back.length)).fill("0"), ...back];
  return `${groups.slice(0, 4).map((g) => g.replace(/^0+(?=.)/, "")).join(":")}::/64`;
}

async function clientIp(request, env) {
  const key = request.headers.get("x-roalt-gateway");
  const forwarded = request.headers.get("x-roalt-client-ip");
  if (env.GATEWAY_KEY && key && forwarded && (await sha256hex(key)) === (await sha256hex(env.GATEWAY_KEY))) return forwarded;
  return request.headers.get("cf-connecting-ip") ?? "unknown";
}

async function limitLogins(request, env, store, now) {
  const { mine, all } = await store.hit(limitKey(await clientIp(request, env)), now, LOGIN_WINDOW_MS);
  if (mine > LOGINS_PER_WINDOW || all > ALL_LOGINS_PER_WINDOW) throw new Refusal(429, "rate_limited");
}

async function readBody(request) {
  try {
    return (await request.json()) ?? {};
  } catch {
    throw badRequest();
  }
}

const randomToken = () => b64url(crypto.getRandomValues(new Uint8Array(32)));

async function openSession(env, store, { user, name }, install, now) {
  if (!(await isQa(env, store, user, now))) throw notQa();
  const token = randomToken();
  await store.createSession(await sha256hex(token), user, name, install, now);
  return json(200, { token, user: { id: user, name } });
}

async function login(request, env, store, ctx, now) {
  await limitLogins(request, env, store, now);
  const { code, verifier, nonce, install } = await readBody(request);
  if (!fits(CODE, code) || !fits(VERIFIER, verifier) || !fits(NONCE, nonce) || !fits(UUID, install)) throw badRequest();
  const tokens = await exchange(env, code, verifier);
  if (typeof tokens?.refresh_token === "string") ctx.waitUntil(revoke(env, tokens.refresh_token));
  return openSession(env, store, await verifyIdToken(tokens?.id_token, env, nonce, now), install, now);
}

async function startCode(request, env, store, now) {
  await limitLogins(request, env, store, now);
  const { user, install } = await readBody(request);
  if (!fits(USER_ID, user) || !fits(UUID, install)) throw badRequest();
  if (!(await isQa(env, store, user, now))) throw notQa();
  const { name } = await cloudUser(env, user);
  const words = Array.from(crypto.getRandomValues(new Uint8Array(CODE_WORDS)), (b) => WORDS[b % WORDS.length]).join(" ");
  const ticket = randomToken();
  await store.createCode(await sha256hex(ticket), user, words, install, now);
  return json(200, { ticket, code: words, user: { id: user, name } });
}

export function shows(about, words) {
  return ` ${about.toLowerCase().replace(/[^a-z]+/g, " ")} `.includes(` ${words} `);
}

async function finishCode(request, env, store, now) {
  await limitLogins(request, env, store, now);
  const { ticket } = await readBody(request);
  if (!fits(TOKEN, ticket)) throw badRequest();
  const hash = await sha256hex(ticket);
  const started = await store.code(hash, now, CODE_LASTS_MS);
  if (!started) throw codeExpired();
  const { name, about } = await cloudUser(env, started.user);
  if (!shows(about, started.words)) throw codeMissing();
  const opened = await openSession(env, store, { user: started.user, name }, started.install, now);
  await store.endCode(hash);
  return opened;
}

async function status(request, env, store, now) {
  const s = await authed(request, env, store, now);
  const iat = Math.floor(now / 1000);
  const lease = await signLease(env, { v: 1, sub: s.user, name: s.name, install: s.install, iat, exp: iat + LEASE_S });
  return json(200, { lease, latest: await readLatest(env) });
}

export function byteRange(range, size) {
  const offset = "suffix" in range ? Math.max(0, size - range.suffix) : (range.offset ?? 0);
  if (offset >= size) return null;
  const length = "suffix" in range ? size - offset : (range.length ?? size - offset);
  return { offset, length: Math.min(length, size - offset) };
}

async function download(request, env, store, now, file, version, sig) {
  const s = await authed(request, env, store, now);
  const ranged = request.headers.has("range");
  let obj;
  try {
    obj = await env.BUCKET.get(`qa/${file}`, ranged ? { range: request.headers } : undefined);
  } catch {
    if (ranged) throw new Refusal(416, "bad_range");
    throw unavailable();
  }
  if (!obj) return json(404, { error: "not_found" });
  const headers = new Headers();
  obj.writeHttpMetadata(headers);
  headers.set("content-type", "application/octet-stream");
  headers.set("etag", obj.httpEtag);
  headers.set("accept-ranges", "bytes");
  headers.set("cache-control", "no-store");
  let status = 200;
  let offset = 0;
  if (ranged && obj.range) {
    const r = byteRange(obj.range, obj.size);
    if (!r) {
      await obj.body.cancel();
      return json(416, { error: "bad_range" });
    }
    offset = r.offset;
    status = 206;
    headers.set("content-range", `bytes ${r.offset}-${r.offset + r.length - 1}/${obj.size}`);
    headers.set("content-length", String(r.length));
  } else {
    headers.set("content-length", String(obj.size));
  }
  if (!sig && offset === 0) await store.logDownload(s.user, version, now);
  return new Response(obj.body, { status, headers });
}

async function logout(request, store) {
  const token = bearer(request);
  if (token) await store.endSession(await sha256hex(token));
  return json(204, null);
}

export async function handle(request, env, store, ctx, now) {
  const { pathname } = new URL(request.url);
  try {
    if (request.method === "POST" && pathname === "/v1/login") return await login(request, env, store, ctx, now);
    if (request.method === "POST" && pathname === "/v1/code") return await startCode(request, env, store, now);
    if (request.method === "POST" && pathname === "/v1/code/login") return await finishCode(request, env, store, now);
    if (request.method === "GET" && pathname === "/v1/status") return await status(request, env, store, now);
    if (request.method === "POST" && pathname === "/v1/logout") return await logout(request, store);
    const d = request.method === "GET" && DOWNLOAD.exec(pathname);
    if (d) return await download(request, env, store, now, d[1], d[2], !!d[3]);
    return json(404, { error: "not_found" });
  } catch (e) {
    if (e instanceof Refusal) return json(e.status, { error: e.code });
    console.error("qa-gate: unexpected failure", e?.name);
    return json(500, { error: "internal" });
  }
}
