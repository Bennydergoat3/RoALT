const B62 = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const PREFIX = "roalt_";
const BODY = 40;
const CHECK = 6;
const SHAPE = /^roalt_[0-9A-Za-z]{46}$/;
const utf8 = new TextEncoder();

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

export function crc32(text) {
  let c = 0xffffffff;
  for (const b of utf8.encode(text)) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function base62(n, width) {
  let s = "";
  for (let i = 0; i < width; i++) {
    s = B62[n % 62] + s;
    n = Math.floor(n / 62);
  }
  return s;
}

const checksum = (head) => base62(crc32(head), CHECK);

export function newKey() {
  let body = "";
  while (body.length < BODY) {
    for (const b of crypto.getRandomValues(new Uint8Array(64))) if (b < 248 && body.length < BODY) body += B62[b % 62];
  }
  return PREFIX + body + checksum(PREFIX + body);
}

export function wellFormed(key) {
  return typeof key === "string" && SHAPE.test(key) && key.slice(-CHECK) === checksum(key.slice(0, -CHECK));
}

export const displayOf = (key) => key.slice(0, PREFIX.length + 8);
