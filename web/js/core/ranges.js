// Ranges of days a page's widgets show (docs/027): today, the last 7 or 30 days, this
// week, month, quarter or year, all the time, or own dates — in the member's time zone.
// Pure, so it is tested with `node --test`.

const DAY = 86_400_000;

export const PRESETS = ["today", "d7", "d30", "week", "month", "quarter", "year", "all"];

const iso = (d) => d.toISOString().slice(0, 10);
const utc = (s) => new Date(`${s}T00:00:00Z`);
const add = (s, days) => iso(new Date(utc(s).getTime() + days * DAY));

/** The member's today, `YYYY-MM-DD`, in the zone `tz`. */
export function dayIn(tz, now = new Date()) {
  try {
    return new Intl.DateTimeFormat("en-CA", { timeZone: tz, year: "numeric", month: "2-digit", day: "2-digit" }).format(now);
  } catch {
    return iso(now);
  }
}

/** Days a list filter on a date may name; the server counts the same (`fields/relative.rs`). */
export const DAY_WORDS = ["today", "yesterday", "tomorrow", "week_start", "month_start"];

/** The day a word stands for, counted from `today` (`YYYY-MM-DD`); weeks start on Monday. */
export function dayOfWord(word, today) {
  if (word === "today") return today;
  if (word === "yesterday") return add(today, -1);
  if (word === "tomorrow") return add(today, 1);
  if (word === "week_start") return calendar(today, "week").from;
  if (word === "month_start") return calendar(today, "month").from;
  return null;
}

/** The first and last day of the calendar period `today` is in. */
function calendar(today, unit) {
  const d = utc(today);
  const y = d.getUTCFullYear();
  const m = d.getUTCMonth();
  if (unit === "week") {
    const back = (d.getUTCDay() + 6) % 7;
    const from = add(today, -back);
    return { from, to: add(from, 6) };
  }
  const months = { month: 1, quarter: 3, year: 12 }[unit];
  const first = unit === "year" ? 0 : unit === "quarter" ? m - (m % 3) : m;
  return { from: iso(new Date(Date.UTC(y, first, 1))), to: iso(new Date(Date.UTC(y, first + months, 0))) };
}

/**
 * The range of a preset: `{ from, to }`, or `{ all: true, to }` for all the time; whole
 * calendar periods, so "this week" is compared with the week before and against a goal
 * of a week.
 */
export function presetRange(key, today) {
  switch (key) {
    case "today":
      return { from: today, to: today };
    case "d7":
      return { from: add(today, -6), to: today };
    case "d30":
      return { from: add(today, -29), to: today };
    case "week":
    case "month":
    case "quarter":
    case "year":
      return calendar(today, key);
    case "all":
      return { all: true, to: today };
    default:
      return null;
  }
}

/** Query parameters of a range for a block's data. */
export function rangeParams(r) {
  if (!r) return [];
  if (r.all) return [["range", "all"]];
  return [
    ["from", r.from],
    ["to", r.to],
  ];
}

/** Days in a range, both ends counted. */
export const rangeDays = (r) => Math.round((utc(r.to) - utc(r.from)) / DAY) + 1;
