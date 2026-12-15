export const ETW_TOLERANCE = 0.15;
export const MIN_STABILITY = 970;
export const MAX_BASELINE_CPU = 10;

export function inGameFps(windows) {
  let frames = 0;
  let ms = 0;
  for (const w of windows) {
    frames += w.frames;
    ms += w.t1 - w.t0;
  }
  return ms > 0 ? (frames * 1000) / ms : null;
}

function windowsIn(windows, slot, step) {
  return windows.filter((w) => w.slot === slot && w.t0 >= step.t0 && w.t1 <= step.t1);
}

export function stability(hold) {
  if (!hold || !(hold.firstFps > 0) || !(hold.endFps >= 0)) return null;
  return Math.floor((hold.endFps / hold.firstFps) * 1000);
}

export function validate(result, windows, current) {
  const reasons = [];
  let etwSeen = false;

  for (const step of result.steps) {
    for (let slot = 0; slot < step.n; slot++) {
      const mine = windowsIn(windows, slot, step);
      if (mine.length === 0) {
        reasons.push("missing-windows");
        continue;
      }
      const etw = step.etw?.[slot];
      if (typeof etw !== "number") continue;
      etwSeen = true;
      const game = inGameFps(mine);
      if (game !== null && Math.abs(etw - game) > game * ETW_TOLERANCE) reasons.push("mismatch");
    }
  }

  const versions = new Set(windows.map((w) => w.place_version));
  if ([...versions].some((v) => v < current.placeVersion)) reasons.push("stale-version");
  if (windows.some((w) => w.workload_hash !== current.workloadHash)) reasons.push("workload");
  if (!result.ac) reasons.push("battery");
  if (!(result.baselineCpuPct < MAX_BASELINE_CPU)) reasons.push("busy");
  if (!result.hold?.passed) reasons.push("hold");
  const stable = stability(result.hold);
  if (stable === null || stable < MIN_STABILITY) reasons.push("unstable");

  const unique = [...new Set(reasons)];
  return { status: unique.length === 0 ? "verified" : "unverified", reasons: unique, etw: etwSeen, stability: stable };
}
