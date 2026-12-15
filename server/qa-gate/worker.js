import { DurableObject } from "cloudflare:workers";
import { handle } from "./gate.js";
import { Store, STORE_METHODS } from "./store.js";

export default {
  fetch(request, env, ctx) {
    const gate = env.GATE.get(env.GATE.idFromName("gate-v1"));
    const store = Object.fromEntries(STORE_METHODS.map((m) => [m, (...args) => gate.run(m, args)]));
    return handle(request, env, store, ctx, Date.now());
  },
};

export class Gate extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    this.store = new Store(ctx.storage.sql);
  }

  run(method, args) {
    if (!STORE_METHODS.includes(method)) throw new Error(`unknown store method ${method}`);
    return this.store[method](...args);
  }
}
