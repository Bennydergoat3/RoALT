CREATE TABLE IF NOT EXISTS runs (
  id TEXT PRIMARY KEY,
  secret_hash TEXT NOT NULL,
  preset TEXT NOT NULL,
  planned_max INTEGER NOT NULL,
  roalt_version TEXT NOT NULL,
  lab_place_id TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  closed_at INTEGER
);

CREATE TABLE IF NOT EXISTS windows (
  run_id TEXT NOT NULL,
  slot INTEGER NOT NULL,
  t0 INTEGER NOT NULL,
  t1 INTEGER NOT NULL,
  rendering INTEGER NOT NULL,
  frames INTEGER NOT NULL,
  prerender INTEGER NOT NULL,
  heartbeat INTEGER NOT NULL,
  hist TEXT NOT NULL,
  ft_med REAL,
  cpu_med REAL,
  gpu_med REAL,
  mem_total REAL,
  mem_tags TEXT,
  ping REAL,
  focused INTEGER,
  quality INTEGER,
  vw INTEGER,
  vh INTEGER,
  place_version INTEGER NOT NULL,
  workload_hash TEXT NOT NULL,
  received_at INTEGER NOT NULL,
  PRIMARY KEY (run_id, slot, t0)
);

CREATE TABLE IF NOT EXISTS hardware (
  id INTEGER PRIMARY KEY,
  cpu TEXT NOT NULL,
  threads INTEGER NOT NULL,
  ram_gb REAL NOT NULL,
  gpu TEXT NOT NULL,
  vram_gb REAL NOT NULL,
  integrated INTEGER NOT NULL,
  os_build TEXT NOT NULL,
  UNIQUE (cpu, threads, ram_gb, gpu, vram_gb, integrated, os_build)
);

CREATE TABLE IF NOT EXISTS results (
  run_id TEXT PRIMARY KEY,
  preset TEXT NOT NULL,
  n INTEGER NOT NULL,
  more INTEGER NOT NULL,
  limit_by TEXT NOT NULL,
  status TEXT NOT NULL,
  reasons TEXT NOT NULL,
  etw INTEGER NOT NULL,
  stability INTEGER,
  battery INTEGER NOT NULL,
  hw_id INTEGER NOT NULL,
  hw_key TEXT NOT NULL,
  steps TEXT NOT NULL,
  settings_code TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS results_board ON results (preset, status);

CREATE TABLE IF NOT EXISTS public_results (
  id INTEGER PRIMARY KEY,
  class TEXT NOT NULL,
  quality INTEGER NOT NULL,
  overall INTEGER,
  graphics INTEGER,
  cpu INTEGER,
  tests TEXT NOT NULL,
  place_version INTEGER NOT NULL,
  created_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS rate (
  key TEXT NOT NULL,
  at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS rate_key ON rate (key, at);

CREATE TABLE IF NOT EXISTS meta (
  key TEXT PRIMARY KEY,
  value INTEGER NOT NULL
);
