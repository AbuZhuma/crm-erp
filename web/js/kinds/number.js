// A widget of one value, large (docs/023). For a series in time: its last period and the
// change to the one before, "12 · +3 to the previous week". Money in several currencies
// is one line per currency: sums are never mixed.

import { el } from "../core/dom.js";
import { decimalCmp, decimalDiff, errorLine, seriesOf, sincePeriod, valueText } from "./common.js";

function line(s, lang) {
  const last = s.points.at(-1)?.v ?? null;
  const prev = s.points.length > 1 ? s.points.at(-2).v : null;
  let change = null;
  if (s.period && s.unit !== "days" && last !== null && prev !== null) {
    const d = decimalDiff(last, prev, s.scale);
    const sign = decimalCmp(d, "0", s.scale);
    const text = `${sign > 0 ? "+" : ""}${valueText(d, s, lang)} ${sincePeriod(s.period)}`;
    change = el("span", { class: "widget-change text-muted" }, text);
  }
  return el("div", { class: "widget-number" }, el("span", { class: "widget-value" }, valueText(last, s, lang)), change);
}

export function draw(w, data) {
  const list = seriesOf(w, data);
  return el("div", { class: "widget-numbers" }, list.map((s) => (s.error ? errorLine(s) : line(s, w.app.ctx.lang))));
}
