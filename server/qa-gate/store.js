const MAX_SESSIONS = 2;

export class Store {
  constructor(sql) {
    this.sql = sql;
    sql.exec(`CREATE TABLE IF NOT EXISTS sessions (hash TEXT PRIMARY KEY, user TEXT NOT NULL, name TEXT NOT NULL, install TEXT NOT NULL, created INTEGER NOT NULL, used INTEGER NOT NULL)`);
    sql.exec(`CREATE INDEX IF NOT EXISTS sessions_user ON sessions (user)`);
    sql.exec(`CREATE TABLE IF NOT EXISTS verdicts (user TEXT PRIMARY KEY, ok INTEGER NOT NULL, at INTEGER NOT NULL)`);
    sql.exec(`CREATE TABLE IF NOT EXISTS logins (ip TEXT NOT NULL, at INTEGER NOT NULL)`);
    sql.exec(`CREATE TABLE IF NOT EXISTS codes (hash TEXT PRIMARY KEY, user TEXT NOT NULL, words TEXT NOT NULL, install TEXT NOT NULL, at INTEGER NOT NULL)`);
    sql.exec(`CREATE TABLE IF NOT EXISTS downloads (user TEXT NOT NULL, version TEXT NOT NULL, at INTEGER NOT NULL)`);
  }

  rows(query, ...params) {
    return this.sql.exec(query, ...params).toArray();
  }

  hit(ip, now, windowMs) {
    this.sql.exec(`DELETE FROM logins WHERE at <= ?`, now - windowMs);
    this.sql.exec(`INSERT INTO logins (ip, at) VALUES (?, ?)`, ip, now);
    return { mine: this.rows(`SELECT COUNT(*) AS n FROM logins WHERE ip = ?`, ip)[0].n, all: this.rows(`SELECT COUNT(*) AS n FROM logins`)[0].n };
  }

  createCode(hash, user, words, install, now) {
    this.sql.exec(`INSERT INTO codes (hash, user, words, install, at) VALUES (?, ?, ?, ?, ?)`, hash, user, words, install, now);
  }

  code(hash, now, lastsMs) {
    this.sql.exec(`DELETE FROM codes WHERE at <= ?`, now - lastsMs);
    return this.rows(`SELECT user, words, install FROM codes WHERE hash = ?`, hash)[0] ?? null;
  }

  endCode(hash) {
    this.sql.exec(`DELETE FROM codes WHERE hash = ?`, hash);
  }

  createSession(hash, user, name, install, now) {
    this.sql.exec(`INSERT INTO sessions (hash, user, name, install, created, used) VALUES (?, ?, ?, ?, ?, ?)`, hash, user, name, install, now, now);
    this.sql.exec(
      `DELETE FROM sessions WHERE user = ? AND hash NOT IN (SELECT hash FROM sessions WHERE user = ? ORDER BY created DESC, rowid DESC LIMIT ?)`,
      user,
      user,
      MAX_SESSIONS,
    );
  }

  session(hash, now, idleMs) {
    this.sql.exec(`DELETE FROM sessions WHERE used <= ?`, now - idleMs);
    const s = this.rows(`SELECT user, name, install FROM sessions WHERE hash = ?`, hash)[0];
    if (s) this.sql.exec(`UPDATE sessions SET used = ? WHERE hash = ?`, now, hash);
    return s ?? null;
  }

  endSession(hash) {
    this.sql.exec(`DELETE FROM sessions WHERE hash = ?`, hash);
  }

  endUser(user) {
    this.sql.exec(`DELETE FROM sessions WHERE user = ?`, user);
  }

  verdict(user) {
    return this.rows(`SELECT ok, at FROM verdicts WHERE user = ?`, user)[0] ?? null;
  }

  setVerdict(user, ok, now) {
    this.sql.exec(`INSERT INTO verdicts (user, ok, at) VALUES (?, ?, ?) ON CONFLICT (user) DO UPDATE SET ok = excluded.ok, at = excluded.at`, user, ok ? 1 : 0, now);
  }

  logDownload(user, version, now) {
    this.sql.exec(`INSERT INTO downloads (user, version, at) VALUES (?, ?, ?)`, user, version, now);
  }
}

export const STORE_METHODS = ["hit", "createCode", "code", "endCode", "createSession", "session", "endSession", "endUser", "verdict", "setVerdict", "logDownload"];
