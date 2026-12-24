// A widget of one value, large (docs/023, 027). Over a range of days: the value, its
// change to the same days before ("+1 h 20 min · +18 % to 07.12–13.12") and the share of
// its goal with a bar. For a series in time: its last period and the change to the one
// before. Money in several currencies is one line per currency: sums are never mixed.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { styles } from "../ui/styles.js";
import { decimalCmp, decimalDiff, errorLine, readyTitles, seriesOf, share, sincePeriod, valueText } from "./common.js";

export async function ready(w, data) {
  await Promise.all([readyTitles(w, data), styles("analytics")]);
}

const shortDay = (iso, lang) => new Intl.DateTimeFormat(lang, { timeZone: "UTC", day: "2-digit", month: "2-digit" }).format(new Date(`${iso}T00:00:00Z`));
const percent = (x, lang, signed = false) => new Intl.NumberFormat(lang, { style: "percent", maximumFractionDigits: 0, signDisplay: signed ? "exceptZero" : "auto" }).format(x);

/** "+1 h 20 min · +18 %", green up and red down; the days compared with in words. */
function change(last, prev, s, lang, since) {
  if (last === null || prev === null || s.unit === "days") return null;
  const d = decimalDiff(last, prev, s.scale);
  const sign = decimalCmp(d, "0", s.scale);
  const rel = share(Math.abs(Number(d)), Math.abs(Number(prev)));
  const parts = [`${sign > 0 ? "+" : ""}${valueText(d, s, lang)}`];
  if (rel !== null && sign !== 0) parts.push(percent(sign * rel, lang, true));
  const cls = `widget-delta${sign > 0 ? " is-up" : sign < 0 ? " is-down" : ""}`;
  return el("span", { class: "widget-change" }, el("span", { class: cls }, parts.join(" · ")), " ", el("span", { class: "text-muted" }, since));
}

function goalLine(last, s, lang) {
  if (s.goal === null || last === null) return null;
  const part = share(last, s.goal);
  if (part === null) return null;
  const fill = el("span", { class: "progress-fill" });
  fill.style.width = `${Math.min(100, part * 100).toFixed(1)}%`;
  const text = t("widget_of_goal", { p: percent(part, lang), goal: valueText(s.goal, s, lang) });
  return el("div", { class: "widget-goal" }, el("span", {}, text), el("div", { class: "progress", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(Math.min(1, part) * 100)), "aria-label": text }, fill));
}

function line(s, lang) {
  const last = s.points.at(-1)?.v ?? null;
  let delta = null;
  if (s.previous) {
    const prev = s.previous[0]?.v ?? null;
    const p = s.previousRange;
    delta = change(last, prev, s, lang, p ? t("widget_since_days", { from: shortDay(p.from, lang), to: shortDay(p.to, lang) }) : "");
  } else if (s.period && s.points.length > 1) {
    delta = change(last, s.points.at(-2).v, s, lang, sincePeriod(s.period));
  }
  const head = el("div", { class: "widget-number" }, el("span", { class: "widget-value" }, valueText(last, s, lang)), delta);
  return el("div", { class: "widget-numbers" }, head, goalLine(last, s, lang));
}

export function draw(w, data) {
  const list = seriesOf(w, data);
  return el("div", { class: "widget-numbers" }, list.map((s) => (s.error ? errorLine(s) : line(s, w.app.ctx.lang))));
}
