// core.repeat: on which days something happens (docs/023). The same rules as the
// server's `fields/repeat.rs`; `web/tests/repeat-cases.json` holds for both.
//
// A rule as data: `{ kind: "once", date }`, `{ kind: "day" }`, `{ kind: "weekdays" }`,
// `{ kind: "week", days: [1..7], every: 1..8, from: date|null }`, `{ kind: "month", day }`.
// Days of the week: 1 is Monday, 7 is Sunday. Pure: tested with `node --test`.

const DATE = /^(\d{4})-(\d{2})-(\d{2})$/;
const MAX_WEEKS = 8;

/** "2026-12-21" → days since 1970-01-01, or null if it is no real date. */
export function dayNumber(s) {
  const m = DATE.exec(s ?? "");
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const ms = Date.UTC(y, mo - 1, d);
  const back = new Date(ms);
  if (back.getUTCFullYear() !== y || back.getUTCMonth() !== mo - 1 || back.getUTCDate() !== d) return null;
  return ms / 86400000;
}

/** 1 (Monday) to 7 (Sunday). 1970-01-01 was a Thursday. */
const weekday = (n) => ((((n + 3) % 7) + 7) % 7) + 1;

function days(list) {
  const out = [];
  for (const part of list.split(",")) {
    if (!/^[1-7]$/.test(part) || out.includes(Number(part))) return null;
    out.push(Number(part));
  }
  return out.sort((a, b) => a - b);
}

export function parse(s) {
  if (s === "day" || s === "weekdays") return { kind: s };
  const at = (s ?? "").indexOf(":");
  if (at < 0) return null;
  const kind = s.slice(0, at);
  const rest = s.slice(at + 1);
  if (kind === "once") return dayNumber(rest) === null ? null : { kind, date: rest };
  if (kind === "month") return /^([1-9]|[12]\d|3[01])$/.test(rest) ? { kind, day: Number(rest) } : null;
  if (kind === "week") {
    const list = days(rest);
    return list && { kind, days: list, every: 1, from: null };
  }
  const n = /^week\/([2-9])$/.exec(kind);
  if (!n || Number(n[1]) > MAX_WEEKS) return null;
  const [list, from, extra] = rest.split("@");
  const d = days(list ?? "");
  if (!d || extra !== undefined || dayNumber(from) === null) return null;
  return { kind: "week", days: d, every: Number(n[1]), from };
}

/** The one way the server writes it. */
export function text(r) {
  if (r.kind === "once") return `once:${r.date}`;
  if (r.kind === "month") return `month:${r.day}`;
  if (r.kind === "week") {
    const list = [...r.days].sort((a, b) => a - b).join(",");
    return r.every > 1 && r.from ? `week/${r.every}:${list}@${r.from}` : `week:${list}`;
  }
  return r.kind;
}

function lastDay(y, m) {
  return new Date(Date.UTC(y, m, 0)).getUTCDate();
}

/** Does rule `r` happen on day `s` ("YYYY-MM-DD")? */
export function occurs(r, s) {
  const n = dayNumber(s);
  if (n === null) return false;
  const wd = weekday(n);
  if (r.kind === "once") return r.date === s;
  if (r.kind === "day") return true;
  if (r.kind === "weekdays") return wd <= 5;
  if (r.kind === "week") {
    if (!r.days.includes(wd)) return false;
    if (!(r.every > 1 && r.from)) return true;
    const monday = (x) => x - (weekday(x) - 1);
    const weeks = (monday(n) - monday(dayNumber(r.from))) / 7;
    return weeks >= 0 && weeks % r.every === 0;
  }
  if (r.kind === "month") {
    const [y, m, d] = s.split("-").map(Number);
    return d === Math.min(r.day, lastDay(y, m));
  }
  return false;
}
