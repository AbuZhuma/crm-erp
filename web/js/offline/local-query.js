// Records filtered and sorted on the device, for tables without a connection
// (docs/019). The rules are the server's (`db/record_list.rs`): each value is compared
// the way its field type stores it, not as it is shown. Money and decimals are scaled
// whole numbers, date-times are instants, text is compared by code points and searched
// without case. The examples in `web/tests/query-cases.json` hold for both sides.
//
// Pure: no DOM, no storage. Tested with `node --test`.

import { DAY_WORDS, dayOfWord } from "../core/ranges.js";

const DECIMALS = new Set(["core.decimal", "core.money"]);
const INTEGERS = new Set(["core.integer", "core.duration"]);
const COMMON = new Set(["created_at", "updated_at"]);

/** "12.5" at scale 2 → 1250n, as the server's `parse_decimal`; null if it is not one. */
export function scaled(text, scale) {
  const m = /^(-?)(\d+)(?:\.(\d+))?$/.exec(String(text));
  if (!m || (m[3] ?? "").length > scale) return null;
  const digits = BigInt(m[2] + (m[3] ?? "").padEnd(scale, "0"));
  return m[1] ? -digits : digits;
}

function instant(text) {
  const ms = Date.parse(text);
  return Number.isNaN(ms) ? null : ms;
}

/** A value as its type would store it in its first column; null for "no value". */
function stored(field, v) {
  if (v === null || v === undefined || v === "") return null;
  const type = field.type;
  if (DECIMALS.has(type)) return scaled(typeof v === "object" ? v.amount : v, field.scale ?? 2);
  if (type === "core.bool") return v ? 1 : 0;
  if (type === "core.datetime") return instant(v);
  if (INTEGERS.has(type)) return typeof v === "number" ? v : null;
  // The server's JSON text of the list, which `contains` searches with quotes.
  if (type === "core.multi") return v.length ? JSON.stringify(v) : null;
  return String(v);
}

/** A filter value from the query string (`f.<field>=<op>:<raw>`), as the server reads it. */
function filterValue(field, raw, me, today) {
  const type = field.type;
  if (DECIMALS.has(type)) return scaled(raw, field.scale ?? 2);
  if (type === "core.bool") return raw === "true" ? 1 : raw === "false" ? 0 : null;
  if (type === "core.datetime") return instant(raw);
  if (INTEGERS.has(type)) return /^-?\d+$/.test(raw) ? Number(raw) : null;
  if (type === "core.multi") return JSON.stringify(raw);
  if (type === "core.member" && raw === "me") return me;
  if (type === "core.date" && DAY_WORDS.includes(raw)) return today ? dayOfWord(raw, today) : null;
  return raw;
}

/**
 * SQLite's order: numbers by value, text by its UTF-8 bytes, which is code point order.
 * JS compares UTF-16 units, which differs where a character above U+FFFF meets one
 * from U+E000 to U+FFFF; so the first differing place is read as a code point.
 */
export function compare(a, b) {
  if (typeof a !== "string") return a < b ? -1 : a > b ? 1 : 0;
  if (a === b) return 0;
  let i = 0;
  while (i < a.length && i < b.length && a.charCodeAt(i) === b.charCodeAt(i)) i++;
  if (i === a.length) return -1;
  if (i === b.length) return 1;
  return a.codePointAt(i) - b.codePointAt(i);
}

const TESTS = {
  eq: (v, x) => v !== null && compare(v, x) === 0,
  ne: (v, x) => v === null || compare(v, x) !== 0,
  lt: (v, x) => v !== null && compare(v, x) < 0,
  lte: (v, x) => v !== null && compare(v, x) <= 0,
  gt: (v, x) => v !== null && compare(v, x) > 0,
  gte: (v, x) => v !== null && compare(v, x) >= 0,
  empty: (v) => v === null,
  notempty: (v) => v !== null,
  contains: (v, x) => v !== null && v.toLowerCase().includes(x.toLowerCase()),
};

/**
 * How to read a field's stored value from a record. `fields`: the collection's fields as
 * the store gives them (`id`, `type`, `source`, options such as `scale`).
 */
function reader(fields, id) {
  if (COMMON.has(id)) return (r) => instant(r[id]);
  const field = fields.find((f) => f.id === id);
  if (!field) return null;
  const source = field.source === "extra" ? "extra" : "fields";
  return (r) => stored(field, r[source]?.[id]);
}

/**
 * Query parameters (`[key, value]` pairs, as for `/records`) into a plan, or null if a
 * parameter is not understood here: then the copy cannot answer and the screen says so.
 * `me`: the member ID that `me` in a member filter stands for; `today`: the reader's day
 * (`YYYY-MM-DD`) that `today`, `week_start` and the like are counted from.
 */
export function plan(params, fields, me = null, today = null) {
  const filters = [];
  let sort = null;
  let desc = false;
  for (const [key, value] of params) {
    if (key === "sort") {
      desc = value.startsWith("-");
      const id = desc ? value.slice(1) : value;
      if (id !== "id") {
        sort = reader(fields, id);
        if (!sort) return null;
      }
      continue;
    }
    if (!key.startsWith("f.")) return null;
    const id = key.slice(2);
    const read = reader(fields, id);
    const [op, ...rest] = value.split(":");
    const test = TESTS[op];
    if (!read || !test) return null;
    let x = null;
    if (op !== "empty" && op !== "notempty") {
      const field = COMMON.has(id) ? { type: "core.datetime" } : fields.find((f) => f.id === id);
      x = filterValue(field, rest.join(":"), me, today);
      if (x === null) return null;
    }
    filters.push((r) => test(read(r), x));
  }
  return { filters, sort, desc };
}

/** Does a record pass the plan's filters? Deleted records never do. */
export function matches(p, record) {
  return !record.deleted_at && p.filters.every((f) => f(record));
}

/** The records that pass, in the plan's order: no value first ascending, ties by ID. */
export function run(p, records) {
  const out = records.filter((r) => matches(p, r));
  const dir = p.desc ? -1 : 1;
  const byId = (a, b) => compare(a.id, b.id) * dir;
  if (!p.sort) return out.sort(byId);
  const keyed = out.map((r) => ({ r, k: p.sort(r) }));
  keyed.sort((a, b) => {
    if (a.k === null || b.k === null) {
      if (a.k === b.k) return byId(a.r, b.r);
      return (a.k === null ? -1 : 1) * dir;
    }
    return compare(a.k, b.k) * dir || byId(a.r, b.r);
  });
  return keyed.map((x) => x.r);
}
