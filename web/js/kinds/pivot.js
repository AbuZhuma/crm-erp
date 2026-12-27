// A pivot table (docs/027): the groups of a metric's second breakdown as rows, its
// points (periods, options, parts of a date) as columns, totals on the right and at the
// bottom for sums and counts — added exactly, as decimals.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { styles } from "../ui/styles.js";
import { decimalSum, errorLine, FIELD_SERIES, labelsOf, readyTitles, seriesOf, valueText } from "./common.js";
import { metricOf } from "../core/blocks.js";

export async function ready(w, data) {
  await Promise.all([readyTitles(w, data), styles("analytics")]);
}

/** Do the values add up to a total: sums and counts do, averages and scores do not. */
function additive(w, data) {
  const item = data.series[0];
  const op = item?.metric === FIELD_SERIES ? w.block?.field?.op : metricOf(w.app.store, w.def, item?.metric)?.value?.op;
  return op === "sum" || op === "count";
}

export function draw(w, data) {
  const all = seriesOf(w, data);
  const broken = all.filter((s) => s.error);
  const rows = all.filter((s) => !s.error);
  if (!rows.length) return el("div", {}, broken.map(errorLine), el("p", { class: "text-muted widget-empty" }, t("widget_no_data")));
  const { lang } = w.app.ctx;
  const first = rows[0];
  const labels = labelsOf(w, first);
  const sums = additive(w, data);
  const text = (v) => valueText(v, first, lang);
  const head = el("tr", {}, el("th", {}, ""), labels.map((l) => el("th", { scope: "col", title: typeof l === "object" ? l.full : l }, typeof l === "object" ? l.axis : l)), sums ? el("th", { class: "is-total" }, t("widget_total")) : null);
  const body = rows.map((s) =>
    el(
      "tr",
      {},
      el("th", { scope: "row" }, s.name),
      s.points.map((p) => el("td", {}, p.v === null ? "—" : text(p.v))),
      sums ? el("td", { class: "is-total" }, text(decimalSum(s.points.map((p) => p.v), s.scale))) : null,
    ),
  );
  const foot = sums
    ? el(
        "tr",
        {},
        el("th", { scope: "row", class: "is-total" }, t("widget_total")),
        labels.map((_, i) => el("td", { class: "is-total" }, text(decimalSum(rows.map((s) => s.points[i]?.v ?? null), first.scale)))),
        el("td", { class: "is-total" }, text(decimalSum(rows.flatMap((s) => s.points.map((p) => p.v)), first.scale))),
      )
    : null;
  return el("div", {}, el("div", { class: "pivot" }, el("table", {}, el("thead", {}, head), el("tbody", {}, body), foot ? el("tfoot", {}, foot) : null)), broken.map(errorLine));
}
