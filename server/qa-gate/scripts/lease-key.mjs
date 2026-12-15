import { existsSync, realpathSync, writeFileSync } from "node:fs";
import { basename, dirname, join, resolve, sep } from "node:path";

const out = process.argv[2];
if (!out) {
  console.error("usage: node scripts/lease-key.mjs <private-key-file outside the repo>");
  process.exit(1);
}
const file = join(realpathSync.native(dirname(resolve(out))), basename(out));
const repo = realpathSync.native(resolve(import.meta.dirname, "..", "..", ".."));
if ((file + sep).toLowerCase().startsWith((repo + sep).toLowerCase())) {
  console.error(`refusing to write the private key inside the repo: ${file}`);
  process.exit(1);
}
if (existsSync(file)) {
  console.error(`refusing to overwrite ${file}`);
  process.exit(1);
}

const pair = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, true, ["sign", "verify"]);
const priv = await crypto.subtle.exportKey("jwk", pair.privateKey);
const pub = await crypto.subtle.exportKey("jwk", pair.publicKey);
writeFileSync(file, JSON.stringify(priv), { flag: "wx" });
const hex = Buffer.concat([Buffer.from(pub.x, "base64url"), Buffer.from(pub.y, "base64url")]).toString("hex");
console.log(`private JWK written to ${file}`);
console.log(`LEASE_PUBLIC_KEY (for src-tauri): ${hex}`);
