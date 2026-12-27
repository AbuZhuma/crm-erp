// What the kinds of widgets share (docs/023, 027): a block's answer as series to show —
// one per metric, per group of its second breakdown and per currency — values written
// exactly as the server counted them, and the names of points and groups.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDecimal } from "../core/format.js";
import { refTitle } from "../fields/ref.js";
import { isRef, optionIndex, optionLabel, partLabel, periodLabel } from "./labels.js";
import { metricOf } from "../core/blocks.js";

export { periodLabel, optionLabel } from "./labels.js";

export const FIELD_SERIES = "core.field_series";
/** Series slots: the colours of tokens.css, in their order. */
export const SLOTS = 8;

/** How a metric splits its points and its series: `{ by: { field, period?, part? }, split }`. */
export function splitsOf(w, item, metric) {
  if (item.metric === FIELD_SERIES) {
    const f = w.block?.field;
    if (!f) return { by: null, split: null };
    const by = f.by ? { field: f.by } : f.part ? { field: f.date, part: f.part } : { field: f.date, period: item.result?.period ?? "day" };
    return { by, split: f.split ?? null };
  }
  return { by: metric?.by ?? null, split: metric?.split?.field ?? null };
}

/**
 * Every series of the answer: `{ name, slot, metric, collection, unit, scale, period, by,
 * split, group, currency, points, goal, previous, previousRange }`, or `{ name, error }` for a metric the
 * member may not see. `goal` is in the metric's units, scaled to what is shown.
 */
export function seriesOf(w, data) {
  const { store } = w.app;
  const out = [];
  data.series.forEach((item, i) => {
    const own = w.def.series?.[i];
    const metric = metricOf(store, w.def, item.metric);
    const base = title(own?.title) || title(metric?.title) || (item.metric === FIELD_SERIES ? title(w.def.title) : item.metric);
    if (item.error) return out.push({ name: base, error: item.error });
    const r = item.result;
    const { by, split } = splitsOf(w, item, metric);
    r.series.forEach((s, k) => {
      const group = s.group ?? null;
      const groupName = group === null ? null : split && isRef(store, item.collection, split) ? (w.state.records?.get(group) ?? group) : optionLabel(store, item.collection, split, group);
      // With groups the group names the series; with several metrics, the metric does.
      let name = groupName ?? base;
      if (s.currency) name = `${name}, ${s.currency}`;
      const at = group === null ? -1 : optionIndex(store, item.collection, split, group);
      const slot = ((group === null ? out.length : at >= 0 ? at : k) % SLOTS) + 1;
      const previous = r.previous?.series?.find((p) => (p.group ?? null) === group && (p.currency ?? null) === (s.currency ?? null))?.points ?? null;
      const previousRange = r.previous ? { from: r.previous.from, to: r.previous.to } : null;
      out.push({ name, slot, metric, collection: item.collection, unit: r.unit, scale: r.scale, period: r.period ?? null, by, split, group, currency: s.currency ?? null, points: s.points, goal: item.goal ?? null, previous, previousRange });
    });
  });
  return out;
}

/** Titles of the records points and groups are, read before drawing. */
export async function readyTitles(w, data) {
  const { store } = w.app;
  const ids = new Set();
  data.series.forEach((item) => {
    if (item.error || !item.result) return;
    const metric = metricOf(store, w.def, item.metric);
    const { by, split } = splitsOf(w, item, metric);
    for (const s of item.result.series) {
      if (by && !by.period && !by.part && isRef(store, item.collection, by.field)) for (const p of s.points) ids.add(p.x);
      if (split && s.group && isRef(store, item.collection, split)) ids.add(s.group);
    }
  });
  const list = [...ids].filter(Boolean);
  const titles = await Promise.all(list.map((id) => refTitle(store, id)));
  w.state.records = new Map(list.map((id, i) => [id, titles[i]]));
}

/** The names of a series' points. */
export function labelsOf(w, s) {
  const { lang } = w.app.ctx;
  const by = s.by;
  return s.points.map((p) => {
    if (s.period) return periodLabel(p.x, s.period, lang);
    if (by?.part) return partLabel(p.x, by.part, lang);
    if (by && isRef(w.app.store, s.collection, by.field)) return w.state.records?.get(p.x) ?? p.x;
    if (by) return optionLabel(w.app.store, s.collection, by.field, p.x);
    return title(w.def.title);
  });
}

/** Why a series is not shown, in a line. */
export function errorLine(s) {
  const text = s.error === "no_permission" ? t("widget_denied") : errorText({ code: s.error });
  return el("p", { class: "widget-error text-muted" }, `${s.name}: ${text}`);
}

/** A value as people read it: grouped digits, the currency, "N days" for a streak, hours and minutes for time, a percent. */
export function valueText(v, s, lang) {
  if (v === null || v === undefined) return "—";
  if (s.unit === "days") return t("widget_days", { n: formatDecimal(v, lang) });
  if (s.unit === "duration") return hoursText(Number(v));
  if (s.unit === "percent") return `${formatDecimal(v, lang)} %`;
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
export function scaled(v, scale) {
  const neg = v.startsWith("-");
  const [int, frac = ""] = (neg ? v.slice(1) : v).split(".");
  const n = BigInt(int + frac.padEnd(scale, "0").slice(0, scale));
  return neg ? -n : n;
}

/** A scaled integer as a decimal string with `scale` places. */
export function unscaled(n, scale) {
  const neg = n < 0n;
  const digits = (neg ? -n : n).toString().padStart(scale + 1, "0");
  const int = digits.slice(0, digits.length - scale);
  const frac = scale ? `.${digits.slice(-scale)}` : "";
  return `${neg ? "-" : ""}${int}${frac}`;
}

/** `a - b` as a decimal string with `scale` places, exactly. */
export const decimalDiff = (a, b, scale) => unscaled(scaled(a, scale) - scaled(b, scale), scale);

/** The sum of decimal strings with `scale` places, exactly; nothing counts as 0. */
export const decimalSum = (list, scale) => unscaled(list.reduce((acc, v) => acc + (v ? scaled(v, scale) : 0n), 0n), scale);

/** Compare two decimal strings with the same scale: -1, 0 or 1. */
export function decimalCmp(a, b, scale) {
  const d = scaled(a, scale) - scaled(b, scale);
  return d < 0n ? -1 : d > 0n ? 1 : 0;
}

/** `a / b` as a share from 0 up, for bars and percents; none when `b` is 0. */
export function share(a, b) {
  const x = Number(a);
  const y = Number(b);
  return y > 0 ? x / y : null;
}

/** "the previous day / week / month", for "+3 to the previous week". */
export const sincePeriod = (period) => t(`widget_since_${period}`);
