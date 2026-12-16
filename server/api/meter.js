export class MeterStore {
  constructor(sql) {
    this.sql = sql;
    sql.exec(`CREATE TABLE IF NOT EXISTS days (day TEXT PRIMARY KEY, used INTEGER NOT NULL, flushed INTEGER NOT NULL DEFAULT 0)`);
  }

  used(day) {
    return this.sql.exec(`SELECT used FROM days WHERE day = ?`, day).toArray()[0]?.used ?? 0;
  }

  take(day, n, limit) {
    const used = this.used(day);
    if (used + n > limit) return { ok: false, used };
    this.sql.exec(`INSERT INTO days (day, used) VALUES (?, ?) ON CONFLICT (day) DO UPDATE SET used = used + excluded.used`, day, n);
    return { ok: true, used: used + n };
  }

  give(day, n) {
    this.sql.exec(`UPDATE days SET used = MAX(0, used - ?) WHERE day = ?`, n, day);
  }

  pending() {
    return this.sql.exec(`SELECT day, used FROM days WHERE used != flushed`).toArray();
  }

  markFlushed(rows, keepFrom) {
    for (const r of rows) this.sql.exec(`UPDATE days SET flushed = ? WHERE day = ?`, r.used, r.day);
    this.sql.exec(`DELETE FROM days WHERE day < ? AND used = flushed`, keepFrom);
  }
}

export const FLUSH_MS = 60_000;
export const USAGE_UPSERT =
  "INSERT INTO usage_daily (dev_id, day, bench_calls) VALUES (?, ?, ?) ON CONFLICT (dev_id, day) DO UPDATE SET bench_calls = excluded.bench_calls";
