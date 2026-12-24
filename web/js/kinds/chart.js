// A widget of lines or bars (docs/023): one to four series over the same periods or
// options, goal lines dashed. With several series a legend names them; "Table" shows the
// same numbers as a table, for whoever reads them better that way.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { Chart } from "../ui/chart.js";
import { refTitle } from "../fields/ref.js";
import { errorLine, optionLabel, periodLabel, plotted, seriesOf, valueText } from "./common.js";

const MAX = 4;

/** Split by a reference: its points are records, named by their titles. */
const byRecords = (store, s) => {
  const by = s.metric?.by;
  return Boolean(by) && store.fieldsOf(s.collection).find((f) => f.id === by.field)?.type === "core.ref";
};

/** Titles of the records the points are, read before drawing. */
export async function ready(w, data) {
  const { store } = w.app;
  const ids = [...new Set(seriesOf(w, data).flatMap((s) => (byRecords(store, s) ? s.points.map((p) => p.x) : [])))];
  const titles = await Promise.all(ids.map((id) => refTitle(store, id)));
  w.state.records = new Map(ids.map((id, i) => [id, titles[i]]));
}

function labelsOf(w, s) {
  const by = s.metric?.by;
  const { lang } = w.app.ctx;
  return s.points.map((p) => {
    if (s.period) return periodLabel(p.x, s.period, lang);
    if (byRecords(w.app.store, s)) return w.state.records?.get(p.x) ?? p.x;
    if (by) return optionLabel(w.app.store, s.collection, by.field, p.x);
    return title(w.def.title);
  });
}

/** Tick values: round numbers, grouped as the language groups them; time in hours. */
const tickFormat = (lang, unit) => {
  const f = new Intl.NumberFormat(lang, { notation: "compact", maximumFractionDigits: 1 });
  return unit === "duration" ? (v) => `${f.format(v)} ${t("dur_h")}` : (v) => f.format(v);
};

function table(labels, series, lang) {
  const text = (l) => (typeof l === "object" ? l.full : l);
  return el(
    "div",
    { class: "widget-table" },
    el(
      "table",
      { class: "plain-table" },
      el("thead", {}, el("tr", {}, el("th", {}, ""), series.map((s) => el("th", { class: "num" }, s.name)))),
      el("tbody", {}, labels.map((l, i) => el("tr", {}, el("th", { scope: "row" }, text(l)), series.map((s) => el("td", { class: "num" }, valueText(s.points[i]?.v ?? null, s, lang)))))),
    ),
  );
}

export function draw(w, data) {
  const all = seriesOf(w, data);
  const broken = all.filter((s) => s.error);
  const shown = all.filter((s) => !s.error).slice(0, MAX);
  const { lang } = w.app.ctx;
  if (!shown.length) return el("div", {}, broken.map(errorLine));
  // Empty axes say nothing: no points, or only nothing and zeros, is said in words.
  if (shown.every((s) => s.points.every((p) => p.v === null || Number(p.v) === 0))) return el("div", {}, broken.map(errorLine), el("p", { class: "text-muted widget-empty" }, t("widget_no_data")));
  const labels = labelsOf(w, shown[0]);
  const series = shown.map((s) => ({
    name: s.name,
    values: s.points.map((p) => (p.v === null ? null : plotted(p.v, s))),
    texts: s.points.map((p) => (p.v === null ? "" : valueText(p.v, s, lang))),
  }));
  const lines = (data.lines ?? []).map((l) => ({ value: plotted(l.value, shown[0]), title: `${title(l.title)}: ${valueText(l.value, shown[0], lang)}` }));
  const chart = new Chart({ labels, series, lines, bar: w.def.chart === "bar", format: tickFormat(lang, shown[0].unit), label: title(w.def.title) });
  w.onDestroy(() => chart.destroy());
  const legend = series.length > 1 ? el("ul", { class: "chart-legend" }, series.map((s, k) => el("li", {}, el("span", { class: `chart-key chart-series-${k + 1}` }), s.name))) : null;
  const body = el("div", { class: "widget-chart" }, legend, chart.node);
  const asTable = table(labels, shown, lang);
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
