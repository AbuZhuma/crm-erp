// A distribution (docs/027): each group's share of the total as a horizontal bar with
// its percent and value, the largest first. Bars, not a pie: lengths are read better
// than angles. A group keeps the colour of its option.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { styles } from "../ui/styles.js";
import { errorLine, labelsOf, readyTitles, SLOTS, seriesOf, valueText } from "./common.js";
import { isRef, optionIndex } from "./labels.js";

export async function ready(w, data) {
  await Promise.all([readyTitles(w, data), styles("analytics")]);
}

export function draw(w, data) {
  const [s] = seriesOf(w, data);
  if (!s) return el("p", { class: "text-muted" }, t("widget_no_data"));
  if (s.error) return errorLine(s);
  const { lang } = w.app.ctx;
  const { store } = w.app;
  const labels = labelsOf(w, s);
  const items = s.points
    .map((p, i) => ({ x: p.x, v: p.v, n: Math.max(0, Number(p.v ?? 0)), label: labels[i] }))
    .filter((p) => p.n > 0)
    .sort((a, b) => b.n - a.n);
  const total = items.reduce((a, p) => a + p.n, 0);
  if (!total) return el("p", { class: "text-muted widget-empty" }, t("widget_no_data"));
  const pct = new Intl.NumberFormat(lang, { style: "percent", maximumFractionDigits: 0 });
  const field = s.by?.field;
  const byOption = field && !s.by.part && !isRef(store, s.collection, field);
  return el(
    "ul",
    { class: "shares" },
    items.map((p, k) => {
      const at = byOption ? optionIndex(store, s.collection, field, p.x) : -1;
      const fill = el("span", { class: `share-fill chart-series-${((at >= 0 ? at : k) % SLOTS) + 1}` });
      fill.style.width = `${((p.n / total) * 100).toFixed(1)}%`;
      const name = typeof p.label === "object" ? p.label.full : p.label;
      return el("li", { class: "share-row" }, el("span", { class: "share-name", title: name }, name), el("span", { class: "share-bar" }, fill), el("span", { class: "share-value" }, `${pct.format(p.n / total)} · ${valueText(p.v, s, lang)}`));
    }),
  );
}
