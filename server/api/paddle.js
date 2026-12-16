const DAY = 86_400_000;
const PAST_DUE_GRACE_MS = 7 * DAY;
const SIGNATURE_TOLERANCE_S = 5;
const ACTIVE = new Set(["active", "trialing"]);
const ENDING = new Set(["canceled", "paused"]);
const utf8 = new TextEncoder();

const hex = (bytes) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

export function equalText(a, b) {
  const x = utf8.encode(a);
  const y = utf8.encode(b);
  if (x.length !== y.length) return false;
  let diff = 0;
  for (let i = 0; i < x.length; i++) diff |= x[i] ^ y[i];
  return diff === 0;
}

export async function hmacHex(secret, text) {
  const key = await crypto.subtle.importKey("raw", utf8.encode(secret), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  return hex(new Uint8Array(await crypto.subtle.sign("HMAC", key, utf8.encode(text))));
}

export async function signatureOk(secret, header, raw, now) {
  if (!secret || !header) return false;
  const fields = header.split(";").map((part) => part.split("="));
  const ts = fields.find(([k]) => k === "ts")?.[1];
  const sent = fields.filter(([k, v]) => k === "h1" && v).map(([, v]) => v);
  if (!/^\d{1,12}$/.test(ts ?? "") || !sent.length) return false;
  if (Math.abs(now / 1000 - Number(ts)) > SIGNATURE_TOLERANCE_S) return false;
  const mac = await hmacHex(secret, `${ts}:${raw}`);
  return sent.some((h) => equalText(h, mac));
}

export function tierOf(plans, priceId) {
  return Object.keys(plans).find((name) => name !== "free" && plans[name].price && plans[name].price === priceId) ?? null;
}

export function effectivePlan(dev, now) {
  return dev.plan !== "free" && (dev.plan_until === null || now < dev.plan_until) ? dev.plan : "free";
}

const RANK = { active: 3, trialing: 3, past_due: 2, paused: 1, canceled: 0 };

function planFor(sub, tier) {
  if (ACTIVE.has(sub.status)) return { plan: tier, until: null };
  if (sub.status === "past_due") return { plan: tier, until: sub.past_due_since + PAST_DUE_GRACE_MS };
  if (ENDING.has(sub.status)) return { plan: tier, until: sub.period_end ?? sub.occurred_at };
  return { plan: "free", until: null };
}

function bestPlan(plans, subs) {
  const best = subs.toSorted((a, b) => (RANK[b.status] ?? -1) - (RANK[a.status] ?? -1) || b.occurred_at - a.occurred_at)[0];
  const tier = best && tierOf(plans, best.price_id);
  return tier ? planFor(best, tier) : { plan: "free", until: null };
}

async function developerFor(db, data, subId) {
  const claimed = data.custom_data?.developer_id;
  if (typeof claimed === "string") {
    const row = await db.prepare("SELECT id FROM developers WHERE id = ?").bind(claimed).first();
    if (row) return row.id;
  }
  if (data.customer_id) {
    const row = await db.prepare("SELECT id FROM developers WHERE paddle_customer = ?").bind(data.customer_id).first();
    if (row) return row.id;
  }
  if (subId) {
    const row = await db.prepare("SELECT dev_id FROM subscriptions WHERE paddle_sub = ?").bind(subId).first();
    if (row) return row.dev_id;
  }
  return null;
}

const time = (iso) => {
  const t = Date.parse(iso ?? "");
  return Number.isFinite(t) ? t : null;
};

export async function applyEvent(env, event, now) {
  const db = env.DB;
  const id = event.event_id;
  if (await db.prepare("SELECT 1 AS seen FROM paddle_events WHERE event_id = ?").bind(id).first()) return "duplicate";
  const occurredAt = time(event.occurred_at) ?? now;
  const data = event.data ?? {};
  const type = String(event.event_type ?? "");
  const writes = [db.prepare("INSERT INTO paddle_events (event_id, received_at) VALUES (?, ?)").bind(id, now)];
  const orphan = (reason) =>
    writes.push(
      db
        .prepare("INSERT OR IGNORE INTO paddle_orphans (event_id, type, reason, customer, occurred_at) VALUES (?, ?, ?, ?, ?)")
        .bind(id, type, reason, data.customer_id ?? null, occurredAt),
    );

  if (type.startsWith("subscription.")) {
    const devId = await developerFor(db, data, data.id);
    const priceId = data.items?.[0]?.price?.id ?? "";
    if (!devId) orphan("unknown_developer");
    else if (!tierOf(env.PLANS, priceId)) orphan("unknown_price");
    else {
      const subs = (await db.prepare("SELECT * FROM subscriptions WHERE dev_id = ?").bind(devId).all()).results;
      const stored = subs.find((s) => s.paddle_sub === data.id);
      if (!stored || stored.occurred_at <= occurredAt) {
        const row = {
          paddle_sub: data.id,
          dev_id: devId,
          status: data.status,
          price_id: priceId,
          period_end: time(data.current_billing_period?.ends_at),
          occurred_at: occurredAt,
          past_due_since: data.status !== "past_due" ? null : stored?.status === "past_due" ? stored.past_due_since : occurredAt,
        };
        const { plan, until } = bestPlan(env.PLANS, [...subs.filter((s) => s.paddle_sub !== data.id), row]);
        writes.push(
          db
            .prepare(
              "INSERT INTO subscriptions (paddle_sub, dev_id, status, price_id, period_end, occurred_at, past_due_since) VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT (paddle_sub) DO UPDATE SET status = excluded.status, price_id = excluded.price_id, period_end = excluded.period_end, occurred_at = excluded.occurred_at, past_due_since = excluded.past_due_since",
            )
            .bind(row.paddle_sub, devId, row.status, priceId, row.period_end, occurredAt, row.past_due_since),
          db.prepare("UPDATE developers SET plan = ?, plan_until = ?, paddle_customer = COALESCE(paddle_customer, ?) WHERE id = ?").bind(plan, until, data.customer_id ?? null, devId),
        );
      }
    }
  } else if (type === "transaction.completed") {
    const devId = await developerFor(db, data, data.subscription_id);
    if (!devId) orphan("unknown_developer");
    else if (data.customer_id) writes.push(db.prepare("UPDATE developers SET paddle_customer = COALESCE(paddle_customer, ?) WHERE id = ?").bind(data.customer_id, devId));
  } else if (type.startsWith("adjustment.")) {
    const takesBack = data.status === "approved" && (data.action === "chargeback" || (data.action === "refund" && data.type === "full"));
    if (takesBack) {
      const devId = await developerFor(db, data, data.subscription_id);
      if (!devId) orphan("unknown_developer");
      else writes.push(db.prepare("UPDATE developers SET plan = 'free', plan_until = NULL WHERE id = ?").bind(devId));
    }
  }

  await db.batch(writes);
  return "applied";
}
