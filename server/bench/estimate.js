export const NEIGHBOURS = 10;
export const OUTLIER_MADS = 3;

export function ramBucket(gb) {
  if (gb < 12) return "8";
  if (gb < 24) return "16";
  if (gb < 48) return "32";
  return "64+";
}

const norm = (s) => String(s).trim().toLowerCase().replace(/\s+/g, " ");

export function hwKey(hw) {
  return `${norm(hw.cpu)}|${ramBucket(hw.ram_gb)}|${norm(hw.gpu)}`;
}

export function quantile(sorted, q) {
  if (sorted.length === 0) return null;
  const pos = (sorted.length - 1) * q;
  const lo = Math.floor(pos);
  const hi = Math.ceil(pos);
  return sorted[lo] + (sorted[hi] - sorted[lo]) * (pos - lo);
}

export function withoutOutliers(values) {
  const sorted = [...values].sort((a, b) => a - b);
  const median = quantile(sorted, 0.5);
  const mad = quantile(
    sorted.map((v) => Math.abs(v - median)).sort((a, b) => a - b),
    0.5,
  );
  if (!mad) return sorted;
  return sorted.filter((v) => Math.abs(v - median) <= OUTLIER_MADS * mad);
}

export function uncertainty(samples) {
  if (samples <= 5) return "high";
  if (samples <= 20) return "medium";
  return "low";
}

const FEATURES = ["threads", "ram_gb", "vram_gb", "integrated"];

function standardize(rows) {
  const stats = FEATURES.map((f) => {
    const vals = rows.map((r) => Number(r[f]));
    const mean = vals.reduce((a, b) => a + b, 0) / vals.length;
    const sd = Math.sqrt(vals.reduce((a, b) => a + (b - mean) ** 2, 0) / vals.length) || 1;
    return { mean, sd };
  });
  return (r) => FEATURES.map((f, i) => (Number(r[f]) - stats[i].mean) / stats[i].sd);
}

export function estimate(query, verified) {
  const key = hwKey(query);
  const exact = verified.filter((r) => r.hw_key === key).map((r) => r.n);
  if (exact.length > 0) {
    const kept = withoutOutliers(exact);
    return { n_p25: Math.floor(quantile(kept, 0.25)), n_median: Math.floor(quantile(kept, 0.5)), samples: kept.length, uncertainty: uncertainty(kept.length), basis: "exact" };
  }
  if (verified.length === 0) return { basis: "none" };
  const scale = standardize([...verified, query]);
  const target = scale(query);
  const near = verified
    .map((r) => ({ n: r.n, d: scale(r).reduce((s, v, i) => s + (v - target[i]) ** 2, 0) }))
    .sort((a, b) => a.d - b.d)
    .slice(0, NEIGHBOURS)
    .map((r) => r.n)
    .sort((a, b) => a - b);
  return { n_p25: Math.floor(quantile(near, 0.25)), n_median: Math.floor(quantile(near, 0.5)), samples: near.length, uncertainty: "high", basis: "similar" };
}
