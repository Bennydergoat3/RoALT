import { handle, cleanup } from "./bench.js";

export default {
  fetch(request, env) {
    return handle(request, env, Date.now());
  },
  scheduled(_event, env, ctx) {
    ctx.waitUntil(cleanup(env, Date.now()));
  },
};
