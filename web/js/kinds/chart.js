// A widget of lines or bars (docs/023, 027): series over the same periods, options or
// parts of a date — of several metrics, or of the groups of one metric's second breakdown
// (stacked when the widget says so). Goal lines dashed: the widget's own and the goal of
// its metric. With several series a legend names them; "Table" shows the same numbers.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { Chart } from "../ui/chart.js";
import { styles } from "../ui/styles.js";
import { decimalSum, errorLine, labelsOf, plotted, readyTitles, SLOTS, seriesOf, valueText } from "./common.js";

/** Series past these are folded into "Other": a ninth colour would not be told apart. */
const MAX = SLOTS;

export async function ready(w, data) {
  await readyTitles(w, data);
  const style = w.block?.chart ?? w.def.chart;
  const many = data.series.some((s) => (s.result?.series?.length ?? 0) > 4);
  if (style === "stacked" || many || data.series.some((s) => s.goal)) await styles("analytics");
}

/** Tick values: round numbers, grouped as the language groups them; time in hours. */
const tickFormat = (lang, unit) => {
  const f = new Intl.NumberFormat(lang, { notation: "compact", maximumFractionDigits: 1 });
  if (unit === "duration") return (v) => `${f.format(v)} ${t("dur_h")}`;
  if (unit === "percent") return (v) => `${f.format(v)} %`;
  return (v) => f.format(v);
};

/** At most `MAX` series: the largest, then one "Other" with the rest added up. */
export function folded(list) {
  if (list.length <= MAX) return list;
  const total = (s) => s.points.reduce((sum, p) => sum + Math.abs(Number(p.v ?? 0)), 0);
  const ranked = [...list].sort((a, b) => total(b) - total(a));
  const keep = new Set(ranked.slice(0, MAX - 1));
  const rest = list.filter((s) => !keep.has(s));
  const first = rest[0];
  const other = { ...first, name: t("widget_other"), slot: "other", group: null, points: first.points.map((p, i) => ({ x: p.x, v: decimalSum(rest.map((s) => s.points[i]?.v ?? null), first.scale) })) };
  return [...list.filter((s) => keep.has(s)), other];
}

function table(labels, series, lang, totals) {
  const text = (l) => (typeof l === "object" ? l.full : l);
  return el(
    "div",
    { class: "widget-table" },
    el(
      "table",
      { class: "plain-table" },
      el("thead", {}, el("tr", {}, el("th", {}, ""), series.map((s) => el("th", { class: "num" }, s.name)), totals ? el("th", { class: "num" }, totals.label) : null)),
      el("tbody", {}, labels.map((l, i) => el("tr", {}, el("th", { scope: "row" }, text(l)), series.map((s) => el("td", { class: "num" }, valueText(s.points[i]?.v ?? null, s, lang))), totals ? el("td", { class: "num" }, totals.texts[i]) : null))),
    ),
  );
}

/** Totals of a stack at each point, exactly. */
function stackTotals(shown, lang) {
  const first = shown[0];
  const texts = first.points.map((_, i) => valueText(decimalSum(shown.map((s) => s.points[i]?.v ?? null), first.scale), first, lang));
  return { label: t("widget_total"), texts };
}

export function draw(w, data) {
  const all = seriesOf(w, data);
  const broken = all.filter((s) => s.error);
  const shown = folded(all.filter((s) => !s.error));
  const { lang } = w.app.ctx;
  if (!shown.length) return el("div", {}, broken.map(errorLine));
  // Empty axes say nothing: no points, or only nothing and zeros, is said in words.
  if (shown.every((s) => s.points.every((p) => p.v === null || Number(p.v) === 0))) return el("div", {}, broken.map(errorLine), el("p", { class: "text-muted widget-empty" }, t("widget_no_data")));
  const style = w.block?.chart ?? w.def.chart;
  const stacked = style === "stacked" && shown.length > 1;
  const labels = labelsOf(w, shown[0]);
  const series = shown.map((s) => ({
    name: s.name,
    slot: s.slot,
    values: s.points.map((p) => (p.v === null ? null : plotted(p.v, s))),
    texts: s.points.map((p) => (p.v === null ? "" : valueText(p.v, s, lang))),
  }));
  const goal = shown.find((s) => s.goal !== null);
  const lines = (data.lines ?? []).map((l) => ({ value: plotted(l.value, shown[0]), title: `${title(l.title)}: ${valueText(l.value, shown[0], lang)}` }));
  if (goal) lines.push({ value: plotted(goal.goal, goal), title: `${t("widget_goal")}: ${valueText(goal.goal, goal, lang)}` });
  const totals = stacked ? stackTotals(shown, lang) : null;
  const chart = new Chart({ labels, series, lines, bar: style === "bar", stacked, totals, format: tickFormat(lang, shown[0].unit), label: title(w.def.title) });
  w.onDestroy(() => chart.destroy());
  const legend = series.length > 1 ? el("ul", { class: "chart-legend" }, series.map((s) => el("li", {}, el("span", { class: `chart-key chart-series-${s.slot}` }), s.name))) : null;
  const body = el("div", { class: "widget-chart" }, legend, chart.node);
  const asTable = table(labels, shown, lang, totals);
  asTable.hidden = !w.state.table;
  body.hidden = Boolean(w.state.table);
  const toggle = el("button", { type: "button", class: "btn btn-ghost btn-small widget-toggle", "aria-pressed": String(Boolean(w.state.table)) }, t("widget_table"));
  toggle.addEventListener("click", () => {
    const on = asTable.hidden;
    w.state.table = on;
    asTable.hidden = !on;
    body.hidden = on;
    toggle.setAttribute("aria-pressed", String(on));
  });
  w.tools(toggle);
  return el("div", {}, body, asTable, broken.map(errorLine));
}
