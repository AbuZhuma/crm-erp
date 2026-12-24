// Names of the points of a metric (docs/023, 027): a period (day, week, month, quarter,
// year), a part of a date (weekday, hour), an option of a choice field or a record a
// reference points to.

import { t, title } from "../core/i18n.js";

const DAY = 86_400_000;

function utcDay(iso) {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d));
}

/** The name of a period starting on `iso`: short for the axis, whole for the tooltip. */
export function periodLabel(iso, period, lang) {
  const day = utcDay(iso);
  const fmt = (o) => new Intl.DateTimeFormat(lang, { timeZone: "UTC", ...o }).format(day);
  const year = day.getUTCFullYear();
  if (period === "year") return { axis: String(year), full: String(year) };
  if (period === "quarter") {
    const q = Math.floor(day.getUTCMonth() / 3) + 1;
    const text = t("widget_quarter", { q, year });
    return { axis: q === 1 ? text : t("widget_quarter_short", { q }), full: text };
  }
  // The year is on the axis once it starts: at January.
  if (period === "month") return { axis: day.getUTCMonth() === 0 ? `${fmt({ month: "short" })} ${year}` : fmt({ month: "short" }), full: fmt({ month: "long", year: "numeric" }) };
  const short = fmt({ day: "2-digit", month: "2-digit" });
  if (period === "week") {
    const end = new Intl.DateTimeFormat(lang, { timeZone: "UTC", day: "2-digit", month: "2-digit", year: "numeric" }).format(new Date(day.getTime() + 6 * DAY));
    return { axis: short, full: t("widget_week", { from: short, to: end }) };
  }
  return { axis: short, full: fmt({ weekday: "short", day: "2-digit", month: "long", year: "numeric" }) };
}

/** A weekday (1 is Monday) or an hour (0 to 23). */
export function partLabel(x, part, lang) {
  if (part === "hour") {
    const h = `${String(x).padStart(2, "0")}:00`;
    return { axis: h, full: `${h}–${String((Number(x) + 1) % 24).padStart(2, "0")}:00` };
  }
  // 2024-01-01 was a Monday.
  const day = new Date(Date.UTC(2024, 0, Number(x)));
  const fmt = (weekday) => new Intl.DateTimeFormat(lang, { timeZone: "UTC", weekday }).format(day);
  return { axis: fmt("short"), full: fmt("long") };
}

/** The title of an option of a field in the collection; an own value is itself. */
export function optionLabel(store, collId, fieldId, id) {
  const field = store.fieldsOf(collId).find((f) => f.id === fieldId);
  return title(field?.options?.find((o) => o.id === id)?.title) || id;
}

/** The place of an option among the field's: a group keeps its colour whatever else is shown. */
export function optionIndex(store, collId, fieldId, id) {
  const options = store.fieldsOf(collId).find((f) => f.id === fieldId)?.options ?? [];
  return options.findIndex((o) => o.id === id);
}

export const isRef = (store, collId, fieldId) => store.fieldsOf(collId).find((f) => f.id === fieldId)?.type === "core.ref";
