CREATE TABLE IF NOT EXISTS developers (
  id TEXT PRIMARY KEY,
  gh_id INTEGER NOT NULL UNIQUE,
  gh_login TEXT NOT NULL,
  email TEXT NOT NULL,
  plan TEXT NOT NULL DEFAULT 'free',
  plan_until INTEGER,
  paddle_customer TEXT,
  created_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS developers_customer ON developers (paddle_customer);

CREATE TABLE IF NOT EXISTS keys (
  hash TEXT PRIMARY KEY,
  dev_id TEXT NOT NULL,
  display TEXT NOT NULL,
  name TEXT NOT NULL,
  app_name TEXT,
  created_at INTEGER NOT NULL,
  revoked_at INTEGER
);
CREATE INDEX IF NOT EXISTS keys_dev ON keys (dev_id, display);

CREATE TABLE IF NOT EXISTS sessions (
  hash TEXT PRIMARY KEY,
  dev_id TEXT NOT NULL,
  exp INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_dev ON sessions (dev_id);

CREATE TABLE IF NOT EXISTS subscriptions (
  paddle_sub TEXT PRIMARY KEY,
  dev_id TEXT NOT NULL,
  status TEXT NOT NULL,
  price_id TEXT NOT NULL,
  period_end INTEGER,
  occurred_at INTEGER NOT NULL,
  past_due_since INTEGER
);
CREATE INDEX IF NOT EXISTS subscriptions_dev ON subscriptions (dev_id);

CREATE TABLE IF NOT EXISTS paddle_events (
  event_id TEXT PRIMARY KEY,
  received_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS paddle_orphans (
  event_id TEXT PRIMARY KEY,
  type TEXT NOT NULL,
  reason TEXT NOT NULL,
  customer TEXT,
  occurred_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS usage_daily (
  dev_id TEXT NOT NULL,
  day TEXT NOT NULL,
  bench_calls INTEGER NOT NULL DEFAULT 0,
  peak_pcs INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (dev_id, day)
);
