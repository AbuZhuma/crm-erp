// A widget of a share: how much is done of all (docs/023). The first metric is "done",
// the second "all"; of a series in time the current period counts. A bar and "7 of 10".

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorLine, seriesOf, valueText } from "./common.js";

const lastOf = (s) => s.points.at(-1)?.v ?? null;

export function draw(w, data) {
  const [done, all] = seriesOf(w, data);
  if (!done || !all) return el("p", { class: "text-muted" }, t("widget_no_data"));
  const broken = [done, all].filter((s) => s.error);
  if (broken.length) return el("div", {}, broken.map(errorLine));
  const { lang } = w.app.ctx;
  const a = Number(lastOf(done) ?? 0);
  const b = Number(lastOf(all) ?? 0);
  const share = b > 0 ? Math.max(0, Math.min(1, a / b)) : 0;
  const fill = el("span", { class: "progress-fill" });
  fill.style.width = `${(share * 100).toFixed(1)}%`;
  const pct = new Intl.NumberFormat(lang, { style: "percent", maximumFractionDigits: 0 }).format(share);
  const text = t("widget_of", { done: valueText(lastOf(done), done, lang), all: valueText(lastOf(all), all, lang) });
  return el(
    "div",
    { class: "widget-progress" },
    el("div", { class: "widget-number" }, el("span", { class: "widget-value" }, pct), el("span", { class: "widget-change text-muted" }, text)),
    el("div", { class: "progress", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(share * 100)), "aria-label": text }, fill),
  );
}
