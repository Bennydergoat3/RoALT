import { createPublicKey, sign, verify } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { basename } from "node:path";

const check = process.argv[2] === "--check";
const [exe, hex] = process.argv.slice(check ? 3 : 2);
if (!exe || !/^[0-9a-f]{128}$/.test(hex ?? "")) {
  console.error("usage: ROALT_QA_KEY=<pem> node scripts/qa-sign.mjs <installer.exe> <QA public key hex>");
  console.error("       node scripts/qa-sign.mjs --check <installer.exe> <QA public key hex>");
  process.exit(1);
}

const data = Buffer.concat([Buffer.from(`${basename(exe)}\n`), readFileSync(exe)]);
const xy = Buffer.from(hex, "hex");
const pub = createPublicKey({ key: { kty: "EC", crv: "P-256", x: xy.subarray(0, 32).toString("base64url"), y: xy.subarray(32).toString("base64url") }, format: "jwk" });
const valid = (sig) => verify("sha256", data, { key: pub, dsaEncoding: "ieee-p1363" }, sig);

if (check) {
  if (!valid(Buffer.from(readFileSync(`${exe}.sig`, "utf8").trim(), "base64"))) {
    console.error(`qa-sign: ${basename(exe)}.sig does not check out against QA_PUBLIC_KEY`);
    process.exit(1);
  }
  console.log(`checked ${exe}.sig`);
  process.exit(0);
}

const key = process.env.ROALT_QA_KEY;
if (!key) {
  console.error("qa-sign: ROALT_QA_KEY is not set");
  process.exit(1);
}
const sig = sign("sha256", data, { key, dsaEncoding: "ieee-p1363" });
if (!valid(sig)) {
  console.error("qa-sign: the QA key is not the one whose public half is QA_PUBLIC_KEY: RoALT would refuse this installer");
  process.exit(1);
}
writeFileSync(`${exe}.sig`, sig.toString("base64"));
console.log(`signed ${exe}`);
