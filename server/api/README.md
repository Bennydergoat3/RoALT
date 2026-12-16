# RoALT Developer API

The Cloudflare Worker behind api.roalt.dev: paid, key-based access to RoALT Bench estimates and
result cards, a developer portal with GitHub sign-in, and Paddle billing. Full design:
`MASTER-PLAN.md` in the repo root.

## Pieces

| Part | Where |
|---|---|
| Router, keys, quotas, portal, GitHub OAuth | `api.js` |
| Key format (`roalt_` + 40 base62 + 6-char CRC32) | `keys.js` |
| Paddle signature check and plan changes | `paddle.js` |
| Per-developer exact daily counter (Durable Object `Meter`) | `meter.js`, `worker.js` |
| D1 tables | `schema.sql` |
| Landing, portal, docs, `openapi.json`, CSP | `public/` (Static Assets) |

Bench data comes over RPC from `roalt-bench`'s `BenchData` entrypoint, so answers match the public
endpoints exactly. Tiers live in `[vars.PLANS]` in `wrangler.toml`.

## Endpoints

| Call | Auth | Answer |
|---|---|---|
| `GET /v1/bench/estimate` | key | estimate, 1 call |
| `POST /v1/bench/estimates` `{queries:[…1..100]}` | key | `{estimates}`, N calls, all or nothing |
| `GET /v1/bench/results` | key | hall page, `per_page` 1..100 |
| `GET /v1/bench/results/{id}` | key | one card |
| `GET /v1/auth/github`, `…/callback` | — | sign-in (state + PKCE), sets `__Host-roalt_session` |
| `GET /v1/portal/me` | session | plan, usage, keys, plans |
| `POST /v1/portal/keys` `{name}` · `POST …/keys/{id}/rotate` · `DELETE …/keys/{id}` | session + Origin | key shown once |
| `POST /v1/portal/plan` `{plan}` · `POST /v1/portal/billing` | session + Origin | Paddle plan switch, customer portal link |
| `POST /v1/portal/logout` · `DELETE /v1/portal/account` | session + Origin | `204` |
| `GET /v1/portal/admin/orphans` | session, `ADMIN_GH_IDS` | webhook events with no developer |
| `POST /v1/paddle/webhook` | `Paddle-Signature` | `200` |

Errors are `application/problem+json` with a stable `code` (see `public/docs/`).

## Set up (once)

PowerShell, from the repo root. Bench must be deployed first (it exports `BenchData`).

```
cd server/api
npx wrangler@4.173.1 d1 create roalt-api
```

Put the printed `database_id` into `wrangler.toml`, then:

```
npx wrangler@4.173.1 d1 execute roalt-api --remote --file schema.sql
npx wrangler@4.173.1 secret put GITHUB_CLIENT_SECRET
npx wrangler@4.173.1 secret put PADDLE_API_KEY
npx wrangler@4.173.1 secret put PADDLE_WEBHOOK_SECRET
```

- **GitHub:** generate the client secret on the "RoALT Developer API" OAuth app (client ID
  `Ov23liAj7JQ8UHd8ofbv`, already in `wrangler.toml`).
- **Paddle (sandbox first):**
  1. Create a product "RoALT Developer API" with three monthly EUR prices: €9, €29, €99. Put their
     `pri_…` ids into `[vars.PLANS.starter|pro|scale] price`.
  2. Developer tools › Authentication: an API key with subscription write and customer portal
     permissions (`PADDLE_API_KEY`), and a client-side token (`PADDLE_CLIENT_TOKEN` in `[vars]`).
  3. Developer tools › Notifications: destination `https://api.roalt.dev/v1/paddle/webhook`, events
     `subscription.*`, `transaction.completed`, `adjustment.created`, `adjustment.updated`. Its
     secret is `PADDLE_WEBHOOK_SECRET`.
  4. Checkout settings: approve the domain `api.roalt.dev` and set the default payment link to
     `https://api.roalt.dev/portal/`.
- **Admin:** put your GitHub user id into `ADMIN_GH_IDS` to read webhook orphans.

## Deploy

```
npx wrangler@4.173.1 deploy
```

`api.roalt.dev` is a Workers custom domain, so the roalt.dev zone must be active on Cloudflare
first. Going live with Paddle: set `PADDLE_ENV = "live"`, `PADDLE_API = "https://api.paddle.com"`,
the live client token and price ids, then put the live API key and webhook secret.

The live account already has these (product `pro_01m9xb9p4yrtgfxgavr8m0gr2a`):

| Value | Live |
|---|---|
| `PADDLE_CLIENT_TOKEN` | `live_482743122040dcb693d214ac374` |
| `PLANS.starter.price` | `pri_01m9xbagxmzg30damjvv30p40k` |
| `PLANS.pro.price` | `pri_01m9xbb5pewb0ebvxybjmqysyf` |
| `PLANS.scale.price` | `pri_01m9xbbb105egamzjq4gyrcc2z` |

Its webhook already points at `/v1/paddle/webhook` with the same 11 events. Checkout only
opens once Paddle approves `api.roalt.dev` under Website approval; then set the default
payment link to `https://api.roalt.dev/portal/` in Checkout settings. Sandbox subscriptions
stay in the database after the switch; delete them with the sandbox developers.

## Run locally

The `roalt-api` entry in `.claude/launch.json` runs this Worker and Bench together on
`http://localhost:8787`. Create the local tables once:

```
npx wrangler@4.173.1 d1 execute roalt-api --local --persist-to .wrangler/state --file schema.sql
npx wrangler@4.173.1 d1 execute roalt-bench --local --config ../bench/wrangler.toml --persist-to .wrangler/state --file ../bench/schema.sql
```

Put placeholder secrets in `.dev.vars` (gitignored).

## Test

```
node --test "server/api/test/*.test.mjs"
```
