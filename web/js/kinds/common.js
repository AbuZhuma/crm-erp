// What the kinds of widgets share: a block's answer as series to show, values written
// exactly as the server counted them, and the names of the points (a period or an
// option of a choice field).

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDecimal } from "../core/format.js";

/**
 * Every series of the answer, one per currency of each metric:
 * `{ name, metric, collection, unit, scale, period, currency, points }`, or `{ name, error }`
 * for a metric the member may not see.
 */
export function seriesOf(w, data) {
  const out = [];
  data.series.forEach((item, i) => {
    const own = w.def.series?.[i];
    const metric = w.app.store.catalog.metrics.find((m) => m.id === item.metric);
    const name = title(own?.title) || title(metric?.title) || item.metric;
    if (item.error) return out.push({ name, error: item.error });
    const r = item.result;
    for (const s of r.series) {
      out.push({ name: s.currency ? `${name}, ${s.currency}` : name, metric, collection: item.collection, unit: r.unit, scale: r.scale, period: r.period ?? null, currency: s.currency ?? null, points: s.points });
    }
  });
  return out;
}

/** Why a series is not shown, in a line. */
export function errorLine(s) {
  const text = s.error === "no_permission" ? t("widget_denied") : errorText({ code: s.error });
  return el("p", { class: "widget-error text-muted" }, `${s.name}: ${text}`);
}

/** A value as people read it: grouped digits, the currency, "N days" for a streak, hours and minutes for time. */
export function valueText(v, s, lang) {
  if (v === null || v === undefined) return "—";
  if (s.unit === "days") return t("widget_days", { n: formatDecimal(v, lang) });
  if (s.unit === "duration") return hoursText(Number(v));
  const n = formatDecimal(v, lang);
  return s.currency ? `${n} ${s.currency}` : n;
}

/** Seconds as "12 ч 40 м": hours, not days, as time spent is counted; to the minute. */
export function hoursText(seconds) {
  const sign = seconds < 0 ? "−" : "";
  const minutes = Math.round(Math.abs(seconds) / 60);
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return `${sign}${m} ${t("dur_m")}`;
  return `${sign}${h} ${t("dur_h")}${m ? ` ${m} ${t("dur_m")}` : ""}`;
}

/** A value as a chart draws it: time in hours, so the axis reads in hours. */
export const plotted = (v, s) => (s.unit === "duration" ? Number(v) / 3600 : Number(v));

/** A decimal string as a scaled integer, for exact differences. */
function scaled(v, scale) {
  const neg = v.startsWith("-");
  const [int, frac = ""] = (neg ? v.slice(1) : v).split(".");
  const n = BigInt(int + frac.padEnd(scale, "0").slice(0, scale));
  return neg ? -n : n;
}

/** `a - b` as a decimal string with `scale` places, exactly. */
export function decimalDiff(a, b, scale) {
  const d = scaled(a, scale) - scaled(b, scale);
  const neg = d < 0n;
  const digits = (neg ? -d : d).toString().padStart(scale + 1, "0");
  const int = digits.slice(0, digits.length - scale);
  const frac = scale ? `.${digits.slice(-scale)}` : "";
  return `${neg ? "-" : ""}${int}${frac}`;
}

/** Compare two decimal strings with the same scale: -1, 0 or 1. */
export function decimalCmp(a, b, scale) {
  const d = scaled(a, scale) - scaled(b, scale);
  return d < 0n ? -1 : d > 0n ? 1 : 0;
}

const DAY = 86_400_000;

function utcDay(iso) {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d));
}

/** The name of a period starting on `iso`: short for the axis, whole for the tooltip. */
export function periodLabel(iso, period, lang) {
  const day = utcDay(iso);
  const fmt = (o) => new Intl.DateTimeFormat(lang, { timeZone: "UTC", ...o }).format(day);
  // The year is on the axis once it starts: at January.
  if (period === "month") return { axis: day.getUTCMonth() === 0 ? `${fmt({ month: "short" })} ${day.getUTCFullYear()}` : fmt({ month: "short" }), full: fmt({ month: "long", year: "numeric" }) };
  const short = fmt({ day: "2-digit", month: "2-digit" });
  if (period === "week") {
    const end = new Intl.DateTimeFormat(lang, { timeZone: "UTC", day: "2-digit", month: "2-digit", year: "numeric" }).format(new Date(day.getTime() + 6 * DAY));
    return { axis: short, full: t("widget_week", { from: short, to: end }) };
  }
  return { axis: short, full: fmt({ weekday: "short", day: "2-digit", month: "long", year: "numeric" }) };
}

/** The title of an option of the field a metric groups by, in the collection. */
export function optionLabel(store, collId, fieldId, id) {
  const field = store.fieldsOf(collId).find((f) => f.id === fieldId);
  return title(field?.options?.find((o) => o.id === id)?.title) || id;
}

/** "the previous day / week / month", for "+3 to the previous week". */
export const sincePeriod = (period) => t(`widget_since_${period}`);
