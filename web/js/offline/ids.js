// Record IDs made on the device (docs/019): UUIDv7, as the server makes them, so a
// record created without a connection has its ID at once. The time in an ID is the
// server's: the device clock may be off, and the server refuses IDs more than a day
// ahead. The difference is learnt from the `Date` header of the server's answers.

const KEY = "crm-clock-offset";
/** Ignore differences smaller than this: `Date` has whole seconds. */
const NOISE_MS = 2000;

let offset = 0;
try {
  offset = Number(localStorage.getItem(KEY)) || 0;
} catch {
  // No storage (private mode): the device clock is used as it is.
}

/** An answer of the server came with this `Date` header. */
export function noteServerDate(header, now = Date.now()) {
  const server = Date.parse(header ?? "");
  if (Number.isNaN(server)) return;
  const diff = server - now;
  if (Math.abs(diff - offset) < NOISE_MS) return;
  offset = Math.abs(diff) < NOISE_MS ? 0 : diff;
  try {
    localStorage.setItem(KEY, String(offset));
  } catch {
    // Kept for this page only.
  }
}

/** A UUIDv7 for time `ms`: 48 bits of milliseconds, version 7, variant 10, random. */
export function uuidv7(ms = Date.now() + offset) {
  const b = crypto.getRandomValues(new Uint8Array(16));
  let t = BigInt(Math.floor(ms));
  for (let i = 5; i >= 0; i--) {
    b[i] = Number(t & 0xffn);
    t >>= 8n;
  }
  b[6] = 0x70 | (b[6] & 0x0f);
  b[8] = 0x80 | (b[8] & 0x3f);
  const hex = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
