// Showing and reading values by language and time zone. Pure functions, no DOM: tested
// with `node --test`. Decimals and money stay strings all the way: no float ever touches
// an amount.

const LOCALES = { ru: "ru-RU", en: "en-US" };
const locale = (lang) => LOCALES[lang] || lang;

/* Numbers ---------------------------------------------------------------- */

export function formatInteger(n, lang) {
  return typeof n === "number" ? n.toLocaleString(locale(lang)) : "";
}

/** The decimal separator of a language: "," for Russian, "." for English. */
export function decimalPoint(lang) {
  return (1.5).toLocaleString(locale(lang)).charAt(1);
}

/** "-1234.50" → "−1 234,50" (ru) / "-1,234.50" (en), exactly as written. */
export function formatDecimal(s, lang) {
  if (typeof s !== "string" || s === "") return "";
  const neg = s.startsWith("-");
  const [int, frac] = (neg ? s.slice(1) : s).split(".");
  const grouped = BigInt(int).toLocaleString(locale(lang));
  return (neg ? "-" : "") + grouped + (frac ? decimalPoint(lang) + frac : "");
}

/** Group separators a person may type or we showed: spaces, and "," where "." is the point. */
function ungroup(input, lang) {
  const s = String(input).trim().replace(/[\s\u00a0\u202f']/g, "").replace(/^\u2212/, "-");
  return lang && decimalPoint(lang) === "." ? s.replaceAll(",", "") : s;
}

/**
 * What a person typed into a decimal: spaces as group separators; the point is "," or
 * "." in Russian, "." in English (where "," groups thousands, as we show them). Returns
 * `{ value: "1234.50" }` padded to `scale`, or `{ error }` with a string key.
 */
export function parseDecimal(input, scale, lang) {
  const s = ungroup(input, lang);
  if (s === "") return { value: null };
  const m = /^(-?)(\d+)(?:[.,](\d*))?$/.exec(s);
  if (!m) return { error: "v_number" };
  const [, sign, int, frac = ""] = m;
  if (frac.length > scale) return { error: "v_scale", params: { n: scale } };
  const digits = int.replace(/^0+(?=\d)/, "");
  const value = scale > 0 ? `${digits}.${frac.padEnd(scale, "0")}` : digits;
  const zero = /^0(\.0*)?$/.test(value);
  return { value: (sign && !zero ? "-" : "") + value };
}

/** Compare two canonical decimal strings with the same scale: -1, 0 or 1. */
export function compareDecimal(a, b) {
  const scaled = (s) => BigInt(s.replace(".", ""));
  const x = scaled(a);
  const y = scaled(b);
  return x < y ? -1 : x > y ? 1 : 0;
}

/** Whole numbers only; group separators allowed, as for decimals. */
export function parseInteger(input, lang) {
  const s = ungroup(input, lang);
  if (s === "") return { value: null };
  if (!/^-?\d+$/.test(s)) return { error: "v_integer" };
  const n = Number(s);
  if (!Number.isSafeInteger(n)) return { error: "v_integer" };
  return { value: n };
}

export function formatMoney(v, lang) {
  if (!v || typeof v !== "object") return "";
  return `${formatDecimal(v.amount, lang)} ${v.currency ?? ""}`.trim();
}

/* Dates ------------------------------------------------------------------ */

const pad = (n, w = 2) => String(n).padStart(w, "0");

export function isoDate(y, m, d) {
  return `${pad(y, 4)}-${pad(m)}-${pad(d)}`;
}

function validDate(y, m, d) {
  if (y < 1 || y > 9999 || m < 1 || m > 12 || d < 1) return false;
  return d <= new Date(Date.UTC(y, m, 0)).getUTCDate();
}

/** "2026-12-17" → "17.12.2026" (ru) / "12/17/2026" (en). */
export function formatDate(s, lang) {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s ?? "");
  if (!m) return s ?? "";
  const [, y, mo, d] = m;
  return lang === "en" ? `${mo}/${d}/${y}` : `${d}.${mo}.${y}`;
}

/**
 * A typed date: "2026-12-17", "17.12.2026", "17.12.26", "17.12" (this year) in Russian
 * order, or "12/17/2026" in English order. `{ value }` or `{ error }`.
 */
export function parseDate(input, lang, today = new Date()) {
  const s = String(input).trim();
  if (s === "") return { value: null };
  let y;
  let m;
  let d;
  let parts;
  if ((parts = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(s))) [, y, m, d] = parts.map(Number);
  else if ((parts = /^(\d{1,2})[./-](\d{1,2})(?:[./-](\d{2}|\d{4}))?$/.exec(s))) {
    const [a, b] = [Number(parts[1]), Number(parts[2])];
    [d, m] = lang === "en" && s.includes("/") ? [b, a] : [a, b];
    y = parts[3] === undefined ? today.getFullYear() : Number(parts[3]);
    if (y < 100) y += 2000;
  } else return { error: "v_date" };
  if (!validDate(y, m, d)) return { error: "v_date" };
  return { value: isoDate(y, m, d) };
}

/* Time zones --------------------------------------------------------------- */

const zoneFormats = new Map();
function zoneFormat(tz) {
  if (!zoneFormats.has(tz)) {
    zoneFormats.set(
      tz,
      new Intl.DateTimeFormat("en-US", {
        timeZone: tz,
        hourCycle: "h23",
        year: "numeric",
        month: "2-digit",
        day: "2-digit",
        hour: "2-digit",
        minute: "2-digit",
        second: "2-digit",
      }),
    );
  }
  return zoneFormats.get(tz);
}

/** Wall-clock parts of an instant in a time zone. */
export function zonedParts(ms, tz) {
  const parts = {};
  for (const p of zoneFormat(tz).formatToParts(new Date(ms))) parts[p.type] = Number(p.value);
  return { y: parts.year, m: parts.month, d: parts.day, h: parts.hour, mi: parts.minute, s: parts.second };
}

function offset(ms, tz) {
  const p = zonedParts(ms, tz);
  return Date.UTC(p.y, p.m - 1, p.d, p.h, p.mi, p.s) - Math.floor(ms / 1000) * 1000;
}

/** A wall-clock time in a time zone → milliseconds UTC. */
export function zonedToUtc(y, m, d, h, mi, tz) {
  const guess = Date.UTC(y, m - 1, d, h, mi);
  const first = guess - offset(guess, tz);
  const again = offset(first, tz);
  return guess - again;
}

/** "2026-12-17T03:00:00.000Z" in Asia/Bishkek → "17.12.2026 09:00". */
export function formatDateTime(iso, lang, tz) {
  const ms = Date.parse(iso ?? "");
  if (Number.isNaN(ms)) return iso ?? "";
  const p = zonedParts(ms, tz);
  return `${formatDate(isoDate(p.y, p.m, p.d), lang)} ${pad(p.h)}:${pad(p.mi)}`;
}

/** "9:05", "09:05", "905" → `{ h, mi }`, or `{ error }`. */
export function parseTime(input) {
  const s = String(input).trim();
  const m = /^(\d{1,2})(?::?(\d{2}))?$/.exec(s);
  if (!m) return { error: "v_time" };
  const h = Number(m[1]);
  const mi = Number(m[2] ?? 0);
  if (h > 23 || mi > 59) return { error: "v_time" };
  return { h, mi };
}

/** A date and a time typed in the user's zone → ISO UTC, as the API takes it. */
export function toIsoDateTime(date, time, tz) {
  const [y, m, d] = date.split("-").map(Number);
  const ms = zonedToUtc(y, m, d, time.h, time.mi, tz);
  return new Date(ms).toISOString();
}

/* Durations ----------------------------------------------------------------- */

const UNIT_SECONDS = { d: 86400, h: 3600, m: 60, s: 1 };
const UNIT_ALIASES = { d: "d", д: "d", h: "h", ч: "h", m: "m", min: "m", мин: "m", м: "m", s: "s", sec: "s", с: "s", сек: "s" };

/** 5400 → "1 h 30 min" with the given unit names `{ d, h, m, s }`. */
export function formatDuration(seconds, units) {
  if (typeof seconds !== "number") return "";
  if (seconds === 0) return `0 ${units.m}`;
  const out = [];
  let rest = seconds;
  for (const u of ["d", "h", "m", "s"]) {
    const n = Math.floor(rest / UNIT_SECONDS[u]);
    rest -= n * UNIT_SECONDS[u];
    if (n) out.push(`${n} ${units[u]}`);
  }
  return out.join(" ");
}

/** "1:30" (h:mm), "1:30:15", "90" (minutes), "1h 30m", "1ч 30м", "2д" → seconds. */
export function parseDuration(input) {
  const s = String(input).trim().toLowerCase();
  if (s === "") return { value: null };
  let m;
  if ((m = /^(\d+):(\d{1,2})(?::(\d{1,2}))?$/.exec(s))) {
    const [h, mi, sec] = [Number(m[1]), Number(m[2]), Number(m[3] ?? 0)];
    if (mi > 59 || sec > 59) return { error: "v_duration" };
    return { value: h * 3600 + mi * 60 + sec };
  }
  if (/^\d+$/.test(s)) return { value: Number(s) * 60 };
  let total = 0;
  const re = /(\d+)\s*([a-zа-я]+)\s*/gy;
  let pos = 0;
  while (pos < s.length) {
    re.lastIndex = pos;
    const part = re.exec(s);
    const unit = part && UNIT_ALIASES[part[2]];
    if (!unit) return { error: "v_duration" };
    total += Number(part[1]) * UNIT_SECONDS[unit];
    pos = re.lastIndex;
  }
  return { value: total };
}
