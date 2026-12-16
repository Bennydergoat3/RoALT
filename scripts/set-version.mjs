import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  console.error("usage: node scripts/set-version.mjs <x.y.z>");
  process.exit(1);
}
for (const [file, pattern] of [
  ["package.json", /^(\s*"version":\s*")[^"]+/m],
  ["src-tauri/tauri.conf.json", /^(\s*"version":\s*")[^"]+/m],
  ["src-tauri/Cargo.toml", /^(version\s*=\s*")[^"]+/m],
  ["src-tauri/Cargo.lock", /^(name = "roalt"\r?\nversion = ")[^"]+/m],
]) {
  const text = readFileSync(file, "utf8");
  if (!pattern.test(text)) {
    console.error(`set-version: no version found in ${file}`);
    process.exit(1);
  }
  writeFileSync(file, text.replace(pattern, `$1${version}`));
}
console.log(`version ${version}`);
