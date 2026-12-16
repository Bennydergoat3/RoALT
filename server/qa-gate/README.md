# RoALT QA gate

The Cloudflare Worker that decides who gets RoALT QA builds. Only Roblox users who hold the
**QA** role (id `826666087`) in **RoALT Community** (group `32843330`), plus the user ids in
`ALLOW_USER_IDS`, get a session. QA installers live in a private R2 bucket that only this Worker
reads. Full design: `MASTER-PLAN.md` in the repo root.

## Endpoints

| Call | Answer |
|---|---|
| `POST /v1/login` `{code, verifier, nonce, install}` | `200 {token, user:{id,name}}`, `400 bad_request\|bad_code`, `401 bad_token`, `403 not_qa`, `429 rate_limited`, `503 unavailable` |
| `POST /v1/code` `{user, install}` | `200 {ticket, code, user:{id,name}}`, `400`, `403 not_qa`, `429`, `502 roblox_unavailable` |
| `POST /v1/code/login` `{ticket}` | `200 {token, user:{id,name}}`, `400`, `403 not_qa`, `409 code_missing`, `410 code_expired`, `429`, `502` |
| `GET /v1/status` (Bearer) | `200 {lease, latest}`, `401`, `403 not_qa`, `503` |
| `GET /v1/download/RoALT-Setup-<x.y.z-qa.n>.exe[.sig]` (Bearer, Range) | `200`/`206` stream, `401`, `403`, `404`, `416` |
| `POST /v1/logout` (Bearer) | `204` |

- `login` swaps the Roblox OAuth code (PKCE, redirect `roalt://qa/callback`) with the client secret,
  checks the `id_token` against Roblox's JWKS (issuer, audience, expiry, nonce), revokes the Roblox
  refresh token at once, and checks the role with Open Cloud (`roles[]`, so a second role still counts).
- `code` is the sign-in without OAuth, for testers past the 10-user cap Roblox puts on an unreviewed
  OAuth app. The tester puts the five words in their Roblox About text, and `code/login` reads that text
  with Open Cloud. The words are public, so they only count together with the secret `ticket` the app
  holds. A code works once, for 15 minutes. Roblox leaves the text out when the tester's bio isn't visible
  to everyone, which reads as `code_missing`.
- Sessions are 256-bit tokens; only their SHA-256 is stored. Two per user, the oldest is dropped;
  30 days unused ends one. Losing the QA role ends every session of that user.
- Role answers are cached 10 minutes; while Roblox is down an answer up to an hour old is used.
- `lease` is `base64url(JSON {v, sub, name, install, iat, exp}) . base64url(ES256 r‖s)` over the first
  part, valid 72 hours. RoALT checks it with `LEASE_PUBLIC_KEY`.
- `qa.roalt.dev` is a second way in for networks that block `workers.dev`: Caddy on the VPS forwards
  `/v1/*` here. It sends the tester's IP as `X-RoALT-Client-IP`, which counts only when `X-RoALT-Gateway`
  holds `GATEWAY_KEY`. Keep `workers_dev = true`: RoALT tries it first, and QA builds up to 1.9.0-qa.6 know nothing else.
- Logins, codes and code checks together: 10 per IP per 10 minutes. Downloads are logged as user, version, time.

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
npx wrangler@4.173.1 secret put GATEWAY_KEY
npx wrangler@4.173.1 deploy
```

`lease-key.mjs` prints `LEASE_PUBLIC_KEY` for the app. Delete the `.jwk` file once the secret is set
(or keep it somewhere safe outside the repo). The API key needs read access to group `32843330`'s
memberships.

## Gateway (Caddy, `qa.roalt.dev`)

DNS: A and AAAA to the VPS, **DNS only**. Proxied through Cloudflare it would share the blocked addresses.
`/etc/caddy/roalt-qa-gateway.key` holds `GATEWAY_KEY` without a line break, `root:caddy`, mode 0640.

```caddy
qa.roalt.dev {
	handle /v1/* {
		request_body {
			max_size 16KB
		}
		reverse_proxy https://roalt-qa.roalt-counterlive.workers.dev {
			header_up Host roalt-qa.roalt-counterlive.workers.dev
			header_up X-RoALT-Gateway {file./etc/caddy/roalt-qa-gateway.key}
			header_up X-RoALT-Client-IP {remote_host}
			transport http {
				dial_timeout 5s
				compression off
			}
		}
	}
	handle {
		respond 404
	}
	handle_errors 502 503 504 {
		respond 504
	}
}
```

RoALT reads 504 as "this route is broken" and tries the other one; the Worker itself never answers 504.

## Test

```
node --test "server/qa-gate/test/*.test.mjs"
```
