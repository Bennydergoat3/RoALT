# RoALT QA gate

The Cloudflare Worker that decides who gets RoALT QA builds. Only Roblox users who hold the
**QA** role (id `826666087`) in **RoALT Community** (group `32843330`), plus the user ids in
`ALLOW_USER_IDS`, get a session. QA installers live in a private R2 bucket that only this Worker
reads. Full design: `MASTER-PLAN.md` in the repo root.

## Endpoints

| Call | Answer |
|---|---|
| `POST /v1/login` `{code, verifier, nonce, install}` | `200 {token, user:{id,name}}`, `400 bad_request\|bad_code`, `401 bad_token`, `403 not_qa`, `429 rate_limited`, `503 unavailable` |
| `GET /v1/status` (Bearer) | `200 {lease, latest}`, `401`, `403 not_qa`, `503` |
| `GET /v1/download/RoALT-Setup-<x.y.z-qa.n>.exe[.sig]` (Bearer, Range) | `200`/`206` stream, `401`, `403`, `404`, `416` |
| `POST /v1/logout` (Bearer) | `204` |

- `login` swaps the Roblox OAuth code (PKCE, redirect `roalt://qa/callback`) with the client secret,
  checks the `id_token` against Roblox's JWKS (issuer, audience, expiry, nonce), revokes the Roblox
  refresh token at once, and checks the role with Open Cloud (`roles[]`, so a second role still counts).
- Sessions are 256-bit tokens; only their SHA-256 is stored. Two per user, the oldest is dropped;
  30 days unused ends one. Losing the QA role ends every session of that user.
- Role answers are cached 10 minutes; while Roblox is down an answer up to an hour old is used.
- `lease` is `base64url(JSON {v, sub, name, install, iat, exp}) . base64url(ES256 r‖s)` over the first
  part, valid 72 hours. RoALT checks it with `LEASE_PUBLIC_KEY`.
- Logins: 10 per IP per 10 minutes. Downloads are logged as user, version, time.

## R2 layout

```
qa/latest.json                         {"version":"1.8.0-qa.1","notes":"…","size":10219416,"sha256":"<hex>"}
qa/RoALT-Setup-1.8.0-qa.1.exe
qa/RoALT-Setup-1.8.0-qa.1.exe.sig
```

Keep the bucket private: no r2.dev address, no custom domain.

## Set up and deploy

PowerShell:

```
cd server/qa-gate
npx wrangler@4.173.1 r2 bucket create roalt-qa
node scripts/lease-key.mjs $HOME\roalt-qa-lease.jwk
Get-Content $HOME\roalt-qa-lease.jwk | npx wrangler@4.173.1 secret put LEASE_PRIVATE_JWK
npx wrangler@4.173.1 secret put ROBLOX_CLIENT_ID
npx wrangler@4.173.1 secret put ROBLOX_CLIENT_SECRET
npx wrangler@4.173.1 secret put ROBLOX_API_KEY
npx wrangler@4.173.1 deploy
```

`lease-key.mjs` prints `LEASE_PUBLIC_KEY` for the app. Delete the `.jwk` file once the secret is set
(or keep it somewhere safe outside the repo). The API key needs read access to group `32843330`'s
memberships.

## Test

```
node --test "server/qa-gate/test/*.test.mjs"
```
