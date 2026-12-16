import { DurableObject } from "cloudflare:workers";
import { handle, cleanup } from "./api.js";
import { MeterStore, FLUSH_MS, USAGE_UPSERT } from "./meter.js";

const KEEP_DAYS_MS = 2 * 86_400_000;

export default {
  fetch(request, env, ctx) {
    return handle(request, env, ctx, Date.now());
  },
  scheduled(_event, env, ctx) {
    ctx.waitUntil(cleanup(env, Date.now()));
  },
};

export class Meter extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.store = new MeterStore(ctx.storage.sql);
  }

  async take(devId, day, n, limit) {
    const result = this.store.take(day, n, limit);
    if (result.ok && (await this.ctx.storage.getAlarm()) === null) {
      await this.ctx.storage.put("dev", devId);
      await this.ctx.storage.setAlarm(Date.now() + FLUSH_MS);
    }
    return result;
  }

  give(day, n) {
    this.store.give(day, n);
  }

  used(day) {
    return this.store.used(day);
  }

  async forget() {
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
  }

  async alarm() {
    const devId = await this.ctx.storage.get("dev");
    const rows = this.store.pending();
    if (!devId || !rows.length) return;
    await this.env.DB.batch(rows.map((r) => this.env.DB.prepare(USAGE_UPSERT).bind(devId, r.day, r.used)));
    this.store.markFlushed(rows, new Date(Date.now() - KEEP_DAYS_MS).toISOString().slice(0, 10));
  }
}
