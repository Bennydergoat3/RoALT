import { WorkerEntrypoint } from "cloudflare:workers";
import { handle, cleanup, hallPage, estimateFor, estimatesFor, cardFor, MAX_PAGE } from "./bench.js";

const HALL_TTL_MS = 60_000;
const HALL_CACHE_MAX = 500;
const hallCache = new Map();

export class BenchData extends WorkerEntrypoint {
  async hall(query, pageSize) {
    const size = Math.min(MAX_PAGE, Math.max(1, pageSize | 0));
    const key = `${size}:${query}`;
    const hit = hallCache.get(key);
    if (hit && Date.now() - hit.at < HALL_TTL_MS) return hit.page;
    const page = await hallPage(this.env, new URLSearchParams(query), size);
    if (hallCache.size >= HALL_CACHE_MAX) hallCache.clear();
    hallCache.set(key, { at: Date.now(), page });
    return page;
  }

  estimate(query) {
    return estimateFor(this.env, new URLSearchParams(query));
  }

  estimates(queries) {
    return estimatesFor(this.env, queries);
  }

  card(id) {
    return cardFor(this.env, id);
  }
}

export default {
  fetch(request, env) {
    return handle(request, env, Date.now());
  },
  scheduled(_event, env, ctx) {
    ctx.waitUntil(cleanup(env, Date.now()));
  },
};
