const $ = (id) => document.getElementById(id);
const ERRORS = {
  key_limit: "You already have 5 active keys. Revoke one first.",
  subscription_active: "Cancel your subscription in the billing portal first, then delete the account.",
  no_subscription: "There is no subscription yet.",
  paddle_unavailable: "Paddle is not answering. Try again in a minute.",
  bad_request: "That name is not valid (1 to 40 characters).",
};
let me = null;
let paddleReady = false;

function say(text, error = false) {
  const box = $("status");
  box.replaceChildren();
  if (!text) return;
  const p = document.createElement("p");
  p.className = error ? "notice error" : "notice";
  p.textContent = text;
  box.append(p);
}

async function api(method, path, body) {
  const r = await fetch(path, {
    method,
    headers: body ? { "content-type": "application/json" } : {},
    body: body ? JSON.stringify(body) : undefined,
    credentials: "same-origin",
  });
  const data = r.status === 204 ? null : await r.json().catch(() => null);
  if (!r.ok) throw Object.assign(new Error(data?.code ?? "error"), { status: r.status, code: data?.code });
  return data;
}

const fail = (error) => say(ERRORS[error.code] ?? `Something went wrong (${error.code ?? error.message}).`, true);
const date = (iso) => new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
const label = (plan) => plan[0].toUpperCase() + plan.slice(1);

function cell(text, cls) {
  const td = document.createElement("td");
  td.textContent = text;
  if (cls) {
    td.className = cls;
    td.title = text;
  }
  return td;
}

function button(text, cls, onClick) {
  const b = document.createElement("button");
  b.type = "button";
  b.className = cls;
  b.textContent = text;
  b.addEventListener("click", onClick);
  return b;
}

function renderPlan() {
  $("plan-name").textContent = `${label(me.plan)} plan`;
  $("plan-until").textContent = me.planUntil ? `until ${date(me.planUntil)}` : me.subscription ? `(${me.subscription.status.replace("_", " ")})` : "";
  const used = me.today ?? 0;
  $("used").textContent = me.today === null ? "—" : used.toLocaleString();
  $("limit").textContent = me.limits.benchPerDay.toLocaleString();
  $("bar").style.width = `${Math.min(100, (used / me.limits.benchPerDay) * 100)}%`;
  $("history").replaceChildren(
    ...me.history.map((h) => {
      const tr = document.createElement("tr");
      tr.append(cell(h.day), cell(h.bench_calls.toLocaleString()));
      return tr;
    }),
  );
  $("billing").hidden = !me.subscription;
  $("tiers").replaceChildren(
    ...Object.entries(me.plans).toSorted(([, a], [, b]) => a.benchPerDay - b.benchPerDay).map(([name, p]) => {
      const card = document.createElement("div");
      card.className = name === me.plan ? "card tier current" : "card tier";
      const h = document.createElement("h3");
      h.textContent = label(name);
      const price = document.createElement("p");
      price.className = "price";
      price.textContent = p.eur ? `€${p.eur}/mo` : "Free";
      const what = document.createElement("p");
      what.className = "muted";
      what.textContent = `${p.benchPerDay.toLocaleString()} Bench calls a day`;
      card.append(h, price, what);
      if (name === me.plan) {
        const now = document.createElement("p");
        now.textContent = "Your plan";
        card.append(now);
      } else if (p.price && me.subscription) card.append(button(`Switch to ${label(name)}`, "btn ghost", () => switchPlan(name)));
      else if (p.price) card.append(button(`Upgrade to ${label(name)}`, "btn", () => checkout(p.price)));
      return card;
    }),
  );
}

function renderKeys() {
  const active = me.keys.filter((k) => !k.revokedAt);
  $("keys").replaceChildren(
    ...(active.length
      ? active.map((k) => {
          const tr = document.createElement("tr");
          const actions = document.createElement("td");
          actions.className = "row";
          actions.append(
            button("Rotate", "btn ghost", () => rotate(k)),
            button("Revoke", "btn danger", () => revoke(k)),
          );
          tr.append(cell(k.name, "trunc"), cell(`${k.id}…`), cell(date(k.createdAt)), actions);
          return tr;
        })
      : [Object.assign(document.createElement("tr"), { innerHTML: '<td colspan="4" class="muted">No keys yet.</td>' })]),
  );
}

function showSecret(key) {
  $("secret-value").textContent = key;
  $("secret").hidden = false;
  $("secret").focus();
}

async function load() {
  try {
    me = await api("GET", "/v1/portal/me");
  } catch (error) {
    if (error.status === 401) {
      $("signed-out").hidden = false;
      $("signed-in").hidden = true;
      $("logout").hidden = true;
      $("who").hidden = true;
      return;
    }
    return fail(error);
  }
  $("signed-out").hidden = true;
  $("signed-in").hidden = false;
  $("logout").hidden = false;
  $("who").hidden = false;
  $("who").textContent = me.login;
  $("who").title = me.login;
  renderPlan();
  renderKeys();
}

async function rotate(k) {
  if (!confirm(`Rotate "${k.name}"? The old key stops working within 5 seconds.`)) return;
  try {
    showSecret((await api("POST", `/v1/portal/keys/${k.id}/rotate`)).key);
    await load();
  } catch (error) {
    fail(error);
  }
}

async function revoke(k) {
  if (!confirm(`Revoke "${k.name}"? Calls with it fail within 5 seconds.`)) return;
  try {
    await api("DELETE", `/v1/portal/keys/${k.id}`);
    say(`Revoked "${k.name}".`);
    await load();
  } catch (error) {
    fail(error);
  }
}

function initPaddle() {
  if (paddleReady || !window.Paddle || !me?.paddle.token) return paddleReady;
  if (me.paddle.environment === "sandbox") Paddle.Environment.set("sandbox");
  Paddle.Initialize({
    token: me.paddle.token,
    eventCallback: (event) => {
      if (event.name === "checkout.completed") waitForPlan(me.plan);
    },
  });
  paddleReady = true;
  return true;
}

function checkout(priceId) {
  if (!initPaddle()) return say("Checkout is not available right now.", true);
  Paddle.Checkout.open({ items: [{ priceId, quantity: 1 }], customer: { email: me.email }, customData: { developer_id: me.paddle.developerId } });
}

async function waitForPlan(before) {
  say("Payment received. Waiting for your new plan…");
  for (let i = 0; i < 30; i++) {
    await new Promise((r) => setTimeout(r, 2000));
    await load();
    if (me && me.plan !== before) return say(`You are on ${label(me.plan)} now.`);
  }
  say("Your plan will update within a few minutes. Reload this page later.");
}

async function switchPlan(name) {
  if (!confirm(`Switch to ${label(name)}? Paddle charges or credits the difference right away.`)) return;
  try {
    await api("POST", "/v1/portal/plan", { plan: name });
    await waitForPlan(me.plan);
  } catch (error) {
    fail(error);
  }
}

$("billing").addEventListener("click", async () => {
  try {
    location.href = (await api("POST", "/v1/portal/billing")).url;
  } catch (error) {
    fail(error);
  }
});

$("new-key").addEventListener("submit", async (event) => {
  event.preventDefault();
  try {
    showSecret((await api("POST", "/v1/portal/keys", { name: $("key-name").value })).key);
    $("key-name").value = "";
    await load();
  } catch (error) {
    fail(error);
  }
});

$("copy").addEventListener("click", async () => {
  await navigator.clipboard.writeText($("secret-value").textContent);
  say("Key copied.");
});

$("secret-done").addEventListener("click", () => {
  $("secret-value").textContent = "";
  $("secret").hidden = true;
  $("key-name").focus();
});

$("logout").addEventListener("click", async () => {
  await api("POST", "/v1/portal/logout").catch(() => {});
  me = null;
  say("Signed out.");
  await load();
});

$("delete").addEventListener("click", async () => {
  if (!confirm("Delete your developer account? Your keys stop working and your usage history is erased. This cannot be undone.")) return;
  try {
    await api("DELETE", "/v1/portal/account");
    me = null;
    say("Your account is deleted.");
    await load();
  } catch (error) {
    if (error.code === "subscription_active") $("billing").hidden = false;
    fail(error);
  }
});

load();
