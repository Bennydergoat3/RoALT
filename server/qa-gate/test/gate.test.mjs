import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { DatabaseSync } from "node:sqlite";
import { handle, b64url, fromB64url } from "../gate.js";
import { Store } from "../store.js";
import { byteRange, limitKey, shows } from "../gate.js";

const ECDSA = { name: "ECDSA", namedCurve: "P-256" };
const ES256 = { name: "ECDSA", hash: "SHA-256" };
const utf8 = new TextEncoder();
const MIN = 60_000;
const T0 = Date.UTC(2026, 11, 15, 12);

const roblox = await crypto.subtle.generateKey(ECDSA, true, ["sign", "verify"]);
const impostor = await crypto.subtle.generateKey(ECDSA, true, ["sign", "verify"]);
const robloxJwk = { ...(await crypto.subtle.exportKey("jwk", roblox.publicKey)), kid: "kid-1", use: "sig", alg: "ES256" };
const rotated = await crypto.subtle.generateKey(ECDSA, true, ["sign", "verify"]);
const rotatedJwk = { ...(await crypto.subtle.exportKey("jwk", rotated.publicKey)), kid: "kid-2" };
let servedKeys = [robloxJwk];
const lease = await crypto.subtle.generateKey(ECDSA, true, ["sign", "verify"]);

const QA = "groups/32843330/roles/826666087";
const STAFF = "groups/32843330/roles/826666089";
const MEMBER = "groups/32843330/roles/12884901889";

const env = {
  ROBLOX_CLIENT_ID: "client-1",
  ROBLOX_CLIENT_SECRET: "secret-1",
  ROBLOX_API_KEY: "api-key-1",
  GROUP_ID: "32843330",
  QA_ROLE_ID: "826666087",
  ALLOW_USER_IDS: "4864506063",
  REDIRECT_URI: "roalt://qa/callback",
  LEASE_PRIVATE_JWK: JSON.stringify(await crypto.subtle.exportKey("jwk", lease.privateKey)),
};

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

function bucket(files) {
  return {
    async get(key, opts) {
      if (!(key in files)) return null;
      const all = typeof files[key] === "string" ? utf8.encode(files[key]) : files[key];
      let range;
      const header = opts?.range?.get("range");
      if (header) {
        const m = /^bytes=(\d*)-(\d*)$/.exec(header);
        if (!m || (m[1] === "" && m[2] === "")) throw new Error("bad range");
        range = m[1] === "" ? { suffix: Number(m[2]) } : { offset: Number(m[1]), ...(m[2] === "" ? {} : { length: Number(m[2]) - Number(m[1]) + 1 }) };
        if ((range.offset ?? 0) >= all.length) throw new Error("unsatisfiable");
      }
      const start = range ? ("suffix" in range ? all.length - range.suffix : range.offset) : 0;
      const end = range?.length ? start + range.length : all.length;
      return {
        size: all.length,
        httpEtag: '"etag-1"',
        range,
        body: all.slice(start, end),
        writeHttpMetadata() {},
        json: async () => JSON.parse(new TextDecoder().decode(all)),
      };
    },
  };
}

const EXE = Uint8Array.from({ length: 64 }, (_, i) => i);
let store, calls, roles, bios, tokenAnswer, membershipStatus, cloudStatus;

beforeEach(() => {
  store = new Store(sqlite());
  calls = [];
  roles = { "111": [QA, MEMBER], "222": [MEMBER], "333": [STAFF, QA, MEMBER] };
  bios = {};
  tokenAnswer = null;
  membershipStatus = 200;
  cloudStatus = 200;
  env.BUCKET = bucket({
    "qa/latest.json": JSON.stringify({ version: "1.8.0-qa.1", notes: "first", size: 64, sha256: "a".repeat(64) }),
    "qa/RoALT-Setup-1.8.0-qa.1.exe": EXE,
    "qa/RoALT-Setup-1.8.0-qa.1.exe.sig": "c2ln",
  });
});

globalThis.fetch = async (url, init = {}) => {
  url = String(url);
  calls.push({ url, init });
  if (url === "https://apis.roblox.com/oauth/v1/certs") return Response.json({ keys: servedKeys });
  if (url === "https://apis.roblox.com/oauth/v1/token") return tokenAnswer();
  if (url === "https://apis.roblox.com/oauth/v1/token/revoke") return new Response(null, { status: 200 });
  const m = /^https:\/\/apis\.roblox\.com\/cloud\/v2\/groups\/32843330\/memberships\?maxPageSize=10&filter=(.+)$/.exec(url);
  if (m) {
    assert.equal(init.headers["x-api-key"], "api-key-1");
    if (membershipStatus === "down") throw new TypeError("network down");
    if (cloudStatus !== 200) return new Response("", { status: cloudStatus });
    if (membershipStatus !== 200) return new Response("{}", { status: membershipStatus });
    const user = /users\/(\d+)/.exec(decodeURIComponent(m[1]))[1];
    const r = roles[user];
    return Response.json({ groupMemberships: r ? [{ user: `users/${user}`, role: r[0], roles: r }] : [] });
  }
  const cloudUser = /^https:\/\/apis\.roblox\.com\/cloud\/v2\/users\/(\d+)$/.exec(url);
  if (cloudUser) {
    assert.equal(init.headers["x-api-key"], "api-key-1");
    if (cloudStatus !== 200) return new Response("", { status: cloudStatus });
    const about = bios[cloudUser[1]];
    return Response.json({ id: cloudUser[1], name: `user${cloudUser[1]}`, ...(about === undefined ? {} : { about }) });
  }
  const pub = /^https:\/\/groups\.roblox\.com\/v2\/users\/(\d+)\/groups\/roles$/.exec(url);
  if (pub) {
    if (membershipStatus === "down") throw new TypeError("network down");
    if (membershipStatus !== 200) return new Response("{}", { status: membershipStatus });
    const r = roles[pub[1]];
    return Response.json({ data: r ? [{ group: { id: 32843330 }, role: { id: Number(r[0].split("/").pop()) } }] : [] });
  }
  throw new Error(`unexpected fetch ${url}`);
};

async function idToken(claims, { key = roblox.privateKey, kid = "kid-1" } = {}) {
  const head = b64url(utf8.encode(JSON.stringify({ alg: "ES256", kid, typ: "JWT" })));
  const body = b64url(utf8.encode(JSON.stringify(claims)));
  const sig = new Uint8Array(await crypto.subtle.sign(ES256, key, utf8.encode(`${head}.${body}`)));
  return `${head}.${body}.${b64url(sig)}`;
}

const NONCE = "n0nce-n0nce-n0nce-1";
const VERIFIER = "v".repeat(43);
const INSTALL = "9b2f6c1e-3d4a-4b5c-8d6e-7f8091a2b3c4";

function claimsFor(user, over = {}) {
  return { iss: "https://apis.roblox.com/oauth/", aud: "client-1", sub: user, nonce: NONCE, exp: T0 / 1000 + 3600, iat: T0 / 1000, preferred_username: `user${user}`, ...over };
}

function robloxIssues(claims, opts) {
  tokenAnswer = async () => Response.json({ access_token: "at", refresh_token: "rt", id_token: await idToken(claims, opts) });
}

async function call(method, path, { body, token, headers = {}, now = T0 } = {}) {
  const h = new Headers(headers);
  if (token) h.set("authorization", `Bearer ${token}`);
  if (body !== undefined) h.set("content-type", "application/json");
  const pending = [];
  const res = await handle(
    new Request(`https://qa.test${path}`, { method, headers: h, body: body === undefined ? undefined : JSON.stringify(body) }),
    env,
    store,
    { waitUntil: (p) => pending.push(p) },
    now,
  );
  await Promise.all(pending);
  return res;
}

const loginBody = (over = {}) => ({ code: "code-1", verifier: VERIFIER, nonce: NONCE, install: INSTALL, ...over });

async function signIn(user, now = T0) {
  robloxIssues(claimsFor(user, { exp: now / 1000 + 3600 }));
  const res = await call("POST", "/v1/login", { body: loginBody(), now, headers: { "cf-connecting-ip": `ip-${user}-${now}` } });
  assert.equal(res.status, 200);
  return (await res.json()).token;
}

const errorOf = async (res) => (await res.json()).error;

test("a QA member signs in, the code is swapped with the secret and Roblox's refresh token is revoked", async () => {
  robloxIssues(claimsFor("111"));
  const res = await call("POST", "/v1/login", { body: loginBody() });
  assert.equal(res.status, 200);
  const { token, user } = await res.json();
  assert.match(token, /^[A-Za-z0-9_-]{43}$/);
  assert.deepEqual(user, { id: "111", name: "user111" });
  const swap = new URLSearchParams(calls.find((c) => c.url.endsWith("/oauth/v1/token")).init.body);
  assert.equal(swap.get("grant_type"), "authorization_code");
  assert.equal(swap.get("code_verifier"), VERIFIER);
  assert.equal(swap.get("redirect_uri"), "roalt://qa/callback");
  assert.equal(swap.get("client_secret"), "secret-1");
  assert.equal(new URLSearchParams(calls.find((c) => c.url.endsWith("/revoke")).init.body).get("token"), "rt");
});

test("QA as a second role counts; a plain member is refused and gets no session", async () => {
  robloxIssues(claimsFor("333"));
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 200);
  robloxIssues(claimsFor("222"));
  const res = await call("POST", "/v1/login", { body: loginBody() });
  assert.equal(res.status, 403);
  assert.equal(await errorOf(res), "not_qa");
});

test("the allow-listed owner signs in without a role check", async () => {
  robloxIssues(claimsFor("4864506063"));
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 200);
  assert.ok(!calls.some((c) => c.url.includes("/memberships")));
});

test("forged or mismatched id_tokens are refused", async () => {
  const cases = [
    [claimsFor("111"), { key: impostor.privateKey }],
    [claimsFor("111"), { kid: "unknown-kid" }],
    [claimsFor("111", { aud: "someone-else" }), undefined],
    [claimsFor("111", { iss: "https://evil.example/" }), undefined],
    [claimsFor("111", { nonce: "another-nonce-value" }), undefined],
    [claimsFor("111", { exp: T0 / 1000 - 1 }), undefined],
    [claimsFor("111", { sub: "0111" }), undefined],
    [claimsFor("111", { sub: 111 }), undefined],
  ];
  for (const [claims, opts] of cases) {
    robloxIssues(claims, opts);
    const res = await call("POST", "/v1/login", { body: loginBody() });
    assert.equal(res.status, 401, JSON.stringify({ claims, kid: opts?.kid }));
  }
  tokenAnswer = async () => Response.json({ id_token: "not.a-token" });
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 401);
});

test("malformed login bodies are refused before Roblox is asked", async () => {
  for (const body of [{}, loginBody({ code: undefined }), loginBody({ verifier: "short" }), loginBody({ nonce: "x" }), loginBody({ install: "not-a-uuid" }), loginBody({ code: "has space" })]) {
    assert.equal((await call("POST", "/v1/login", { body })).status, 400, JSON.stringify(body));
  }
  const raw = await handle(new Request("https://qa.test/v1/login", { method: "POST", body: "{" }), env, store, { waitUntil() {} }, T0);
  assert.equal(raw.status, 400);
  assert.ok(!calls.some((c) => c.url.endsWith("/oauth/v1/token")));
});

test("a code Roblox rejects is a bad_code, a Roblox outage is roblox_unavailable", async () => {
  tokenAnswer = async () => new Response("{}", { status: 400 });
  assert.equal(await errorOf(await call("POST", "/v1/login", { body: loginBody() })), "bad_code");
  tokenAnswer = async () => new Response("{}", { status: 502 });
  assert.equal(await errorOf(await call("POST", "/v1/login", { body: loginBody() })), "roblox_unavailable");
});

test("logins are limited to 10 per IP per 10 minutes", async () => {
  robloxIssues(claimsFor("111"));
  const from = { "cf-connecting-ip": "1.2.3.4" };
  for (let i = 0; i < 10; i++) assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: from })).status, 200);
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: from })).status, 429);
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: { "cf-connecting-ip": "5.6.7.8" } })).status, 200);
  robloxIssues(claimsFor("111", { exp: (T0 + 11 * MIN) / 1000 + 3600 }));
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: from, now: T0 + 11 * MIN })).status, 200);
});

test("IPv6 logins count per /64, and all logins share a cap", async () => {
  assert.equal(limitKey("2001:db8:1:2:aaaa::1"), "2001:db8:1:2::/64");
  assert.equal(limitKey("2001:DB8:1:2:ffff:0:0:9"), "2001:db8:1:2::/64");
  assert.equal(limitKey("2001:db8::1"), "2001:db8:0:0::/64");
  assert.equal(limitKey("::1"), "0:0:0:0::/64");
  assert.equal(limitKey("1.2.3.4"), "1.2.3.4");
  robloxIssues(claimsFor("111"));
  for (let i = 0; i < 10; i++) assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: { "cf-connecting-ip": `2001:db8:1:2::${i}` } })).status, 200);
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: { "cf-connecting-ip": "2001:db8:1:2::ff" } })).status, 429);
  for (let i = 0; i < 49; i++) await call("POST", "/v1/login", { body: loginBody(), headers: { "cf-connecting-ip": `10.0.0.${i}` } });
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), headers: { "cf-connecting-ip": "10.0.1.1" } })).status, 429, "61st login in the window");
});

test("the gateway's client IP counts only with the gateway key", async () => {
  robloxIssues(claimsFor("111"));
  const via = (key, ip) => ({ "cf-connecting-ip": "141.0.0.1", ...(key && { "x-roalt-gateway": key }), ...(ip && { "x-roalt-client-ip": ip }) });
  const status = async (headers) => (await call("POST", "/v1/login", { body: loginBody(), headers })).status;
  try {
    env.GATEWAY_KEY = "gateway-key-1";
    for (let i = 0; i < 10; i++) assert.equal(await status(via("gateway-key-1", "1.2.3.4")), 200);
    assert.equal(await status(via("gateway-key-1", "1.2.3.4")), 429);
    assert.equal(await status(via("gateway-key-1", "5.6.7.8")), 200, "another tester behind the gateway");
    for (let i = 0; i < 7; i++) assert.equal(await status(via("wrong", `9.9.9.${i}`)), 200);
    assert.equal(await status(via(null, "9.9.9.8")), 200, "no key");
    assert.equal(await status(via("gateway-key-1", null)), 200, "no client IP");
    delete env.GATEWAY_KEY;
    assert.equal(await status(via("undefined", "9.9.9.9")), 200, "no key set on the Worker");
    assert.equal(await status(via("", "9.9.9.10")), 429, "all of those counted for the connecting IP");
  } finally {
    delete env.GATEWAY_KEY;
  }
});

test("ranges are clamped to the file", () => {
  assert.deepEqual(byteRange({ offset: 60, length: 99940 }, 64), { offset: 60, length: 4 });
  assert.deepEqual(byteRange({ suffix: 999 }, 64), { offset: 0, length: 64 });
  assert.deepEqual(byteRange({ offset: 10 }, 64), { offset: 10, length: 54 });
  assert.equal(byteRange({ offset: 64 }, 64), null);
});

test("status signs a 72-hour lease the app can check, and names the latest QA build", async () => {
  assert.equal((await call("GET", "/v1/status")).status, 401);
  assert.equal((await call("GET", "/v1/status", { token: "x".repeat(43) })).status, 401);
  const token = await signIn("111");
  const res = await call("GET", "/v1/status", { token });
  assert.equal(res.status, 200);
  assert.equal(res.headers.get("cache-control"), "no-store");
  const { lease: l, latest } = await res.json();
  assert.deepEqual(latest, { version: "1.8.0-qa.1", notes: "first", size: 64, sha256: "a".repeat(64) });
  const [body, sig] = l.split(".");
  assert.ok(await crypto.subtle.verify(ES256, lease.publicKey, fromB64url(sig), utf8.encode(body)));
  const payload = JSON.parse(new TextDecoder().decode(fromB64url(body)));
  assert.deepEqual(payload, { v: 1, sub: "111", name: "user111", install: INSTALL, iat: T0 / 1000, exp: T0 / 1000 + 72 * 3600 });
});

test("a broken latest.json is reported as no build", async () => {
  const token = await signIn("111");
  for (const latest of ["{", JSON.stringify({ version: "1.8.0", size: 1, sha256: "a".repeat(64) }), JSON.stringify({ version: "1.8.0-qa.1", size: -1, sha256: "a".repeat(64) })]) {
    env.BUCKET = bucket({ "qa/latest.json": latest });
    assert.equal((await (await call("GET", "/v1/status", { token })).json()).latest, null);
  }
  env.BUCKET = bucket({});
  assert.equal((await (await call("GET", "/v1/status", { token })).json()).latest, null);
});

test("losing the QA role ends every session of that user once the cached answer is 10 minutes old", async () => {
  const token = await signIn("111");
  roles["111"] = [MEMBER];
  assert.equal((await call("GET", "/v1/status", { token, now: T0 + 9 * MIN })).status, 200);
  const res = await call("GET", "/v1/status", { token, now: T0 + 11 * MIN });
  assert.equal(res.status, 403);
  roles["111"] = [QA, MEMBER];
  assert.equal((await call("GET", "/v1/status", { token, now: T0 + 12 * MIN })).status, 401);
});

test("while Roblox is down an answer up to an hour old is used, then 502", async () => {
  const token = await signIn("111");
  membershipStatus = 429;
  assert.equal((await call("GET", "/v1/status", { token, now: T0 + 50 * MIN })).status, 200);
  const res = await call("GET", "/v1/status", { token, now: T0 + 61 * MIN });
  assert.equal(res.status, 502);
  membershipStatus = 200;
  assert.equal((await call("GET", "/v1/status", { token, now: T0 + 62 * MIN })).status, 200);
});

test("a third sign-in drops the oldest session; 30 idle days end one; logout ends one", async () => {
  const first = await signIn("111", T0);
  const second = await signIn("111", T0 + 1000);
  const third = await signIn("111", T0 + 2000);
  assert.equal((await call("GET", "/v1/status", { token: first, now: T0 + 3000 })).status, 401);
  assert.equal((await call("GET", "/v1/status", { token: second, now: T0 + 3000 })).status, 200);
  assert.equal((await call("POST", "/v1/logout", { token: second })).status, 204);
  assert.equal((await call("GET", "/v1/status", { token: second, now: T0 + 4000 })).status, 401);
  const day = 24 * 60 * MIN;
  assert.equal((await call("GET", "/v1/status", { token: third, now: T0 + 29 * day })).status, 200);
  assert.equal((await call("GET", "/v1/status", { token: third, now: T0 + 59 * day + 1 })).status, 401);
});

test("downloads need a QA session, stream the bytes, resume with Range, and log whole-file starts", async () => {
  const path = "/v1/download/RoALT-Setup-1.8.0-qa.1.exe";
  assert.equal((await call("GET", path)).status, 401);
  const token = await signIn("111");
  const full = await call("GET", path, { token });
  assert.equal(full.status, 200);
  assert.equal(full.headers.get("content-length"), "64");
  assert.deepEqual(new Uint8Array(await full.arrayBuffer()), EXE);
  const part = await call("GET", path, { token, headers: { range: "bytes=60-" } });
  assert.equal(part.status, 206);
  assert.equal(part.headers.get("content-range"), "bytes 60-63/64");
  assert.deepEqual(new Uint8Array(await part.arrayBuffer()), EXE.slice(60));
  const tail = await call("GET", path, { token, headers: { range: "bytes=-4" } });
  assert.equal(tail.headers.get("content-range"), "bytes 60-63/64");
  assert.equal((await call("GET", path, { token, headers: { range: "bytes=999-" } })).status, 416);
  assert.equal((await call("GET", `${path}.sig`, { token })).status, 200);
  const logged = store.rows("SELECT user, version FROM downloads");
  assert.deepEqual(logged.map((r) => ({ ...r })), [{ user: "111", version: "1.8.0-qa.1" }]);
});

test("only QA installer names can be fetched", async () => {
  const token = await signIn("111");
  for (const p of [
    "/v1/download/RoALT-Setup-1.8.0-qa.2.exe",
    "/v1/download/RoALT-Setup-1.8.0.exe",
    "/v1/download/latest.json",
    "/v1/download/..%2Flatest.json",
    "/v1/download/RoALT-Setup-1.8.0-qa.1.exe/",
    "/v1/nothing",
    "/",
  ]) {
    assert.equal((await call("GET", p, { token })).status, 404, p);
  }
  assert.equal((await call("POST", "/v1/status", { token })).status, 404);
});

test("a demoted user's download is refused", async () => {
  const token = await signIn("111");
  roles["111"] = [MEMBER];
  assert.equal((await call("GET", "/v1/download/RoALT-Setup-1.8.0-qa.1.exe", { token, now: T0 + 11 * MIN })).status, 403);
});

test("a rotated Roblox signing key is fetched once the cached set is a minute old", async () => {
  const later = T0 + 400 * 24 * 60 * MIN;
  robloxIssues(claimsFor("111", { exp: later / 1000 + 3600 }));
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), now: later })).status, 200);
  servedKeys = [robloxJwk, rotatedJwk];
  robloxIssues(claimsFor("111", { exp: later / 1000 + 3600 }), { key: rotated.privateKey, kid: "kid-2" });
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), now: later + 30_000 })).status, 401);
  assert.equal((await call("POST", "/v1/login", { body: loginBody(), now: later + 2 * MIN })).status, 200);
  servedKeys = [robloxJwk];
});

test("Roblox answering with no JSON or not at all is roblox_unavailable, not a crash", async () => {
  tokenAnswer = async () => new Response("<html>blocked</html>", { status: 200 });
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 502);
  tokenAnswer = async () => Response.json(null);
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 401);
  robloxIssues(claimsFor("111"));
  membershipStatus = "down";
  assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 502);
});

test("a refused membership check logs the endpoint and Roblox's status, not the query", async () => {
  robloxIssues(claimsFor("111"));
  membershipStatus = 403;
  const logged = [];
  const warn = console.warn;
  console.warn = (...args) => logged.push(args.join(" "));
  try {
    assert.equal(await errorOf(await call("POST", "/v1/login", { body: loginBody() })), "roblox_unavailable");
  } finally {
    console.warn = warn;
  }
  assert.deepEqual(logged, [
    "qa-gate: Roblox failed /cloud/v2/groups/32843330/memberships 403 ",
    "qa-gate: Roblox failed /v2/users/111/groups/roles 403 ",
  ]);
});

test("when the Open Cloud check fails, Roblox's public group roles decide", async () => {
  cloudStatus = 400;
  const logged = [];
  const warn = console.warn;
  console.warn = (...args) => logged.push(args.join(" "));
  try {
    robloxIssues(claimsFor("111"));
    assert.equal((await call("POST", "/v1/login", { body: loginBody() })).status, 200);
    robloxIssues(claimsFor("222"));
    assert.equal(await errorOf(await call("POST", "/v1/login", { body: loginBody() })), "not_qa");
  } finally {
    console.warn = warn;
  }
  assert.match(logged[0], /^qa-gate: Roblox failed \/cloud\/v2\/groups\/32843330\/memberships 400 /);
});

const startCode = (user, opts = {}) => call("POST", "/v1/code", { body: { user, install: INSTALL }, ...opts });
const finishCode = (ticket, opts = {}) => call("POST", "/v1/code/login", { body: { ticket }, ...opts });

test("a QA member signs in with a code in their About text, once", async () => {
  const started = await startCode("111");
  assert.equal(started.status, 200);
  const { ticket, code, user } = await started.json();
  assert.match(code, /^[a-z]+( [a-z]+){4}$/);
  assert.deepEqual(user, { id: "111", name: "user111" });

  assert.equal(await errorOf(await finishCode(ticket)), "code_missing", "no About text, or a hidden one");
  bios["111"] = "hi, I test games";
  assert.equal((await finishCode(ticket)).status, 409);

  bios["111"] = `hi, I test games\n${code.toUpperCase()}`;
  const done = await finishCode(ticket);
  assert.equal(done.status, 200);
  const { token, user: signedIn } = await done.json();
  assert.deepEqual(signedIn, { id: "111", name: "user111" });
  const { lease: l } = await (await call("GET", "/v1/status", { token })).json();
  assert.equal(JSON.parse(new TextDecoder().decode(fromB64url(l.split(".")[0]))).install, INSTALL);

  assert.equal((await finishCode(ticket)).status, 410, "used up");
});

test("a code seen on someone's profile is useless without the ticket it was made with", async () => {
  const { code } = await (await startCode("111")).json();
  bios["111"] = code;
  const other = await (await startCode("111")).json();
  assert.notEqual(other.code, code);
  assert.equal((await finishCode(other.ticket)).status, 409);
  assert.equal((await finishCode("x".repeat(43))).status, 410);
});

test("a code ends after 15 minutes and only starts for QA members", async () => {
  const { ticket, code } = await (await startCode("111")).json();
  bios["111"] = code;
  assert.equal((await finishCode(ticket, { now: T0 + 15 * MIN })).status, 410);
  assert.equal(await errorOf(await startCode("222")), "not_qa");
  for (const user of ["", "0111", 111, "111/../1", undefined]) assert.equal((await startCode(user)).status, 400, String(user));
  assert.equal((await finishCode("short")).status, 400);
});

test("losing the QA role between the code and the sign-in refuses it", async () => {
  const { ticket, code } = await (await startCode("111")).json();
  bios["111"] = code;
  roles["111"] = [MEMBER];
  assert.equal((await finishCode(ticket, { now: T0 + 11 * MIN })).status, 403);
});

test("codes share the sign-in limit, and a refused API key is reported before anyone edits a profile", async () => {
  const from = { "cf-connecting-ip": "1.2.3.4" };
  for (let i = 0; i < 10; i++) assert.equal((await startCode("111", { headers: from })).status, 200);
  assert.equal((await startCode("111", { headers: from })).status, 429);
  assert.equal((await finishCode("x".repeat(43), { headers: from })).status, 429);
  cloudStatus = 400;
  const warn = console.warn;
  console.warn = () => {};
  try {
    assert.equal(await errorOf(await startCode("111")), "roblox_unavailable");
  } finally {
    console.warn = warn;
  }
});

test("the code must stand as whole words", () => {
  assert.ok(shows("apple, river - cloud", "apple river cloud"));
  assert.ok(!shows("pineapple river cloud", "apple river cloud"));
  assert.ok(!shows("apple river", "apple river cloud"));
  assert.ok(!shows("", "apple river cloud"));
});
