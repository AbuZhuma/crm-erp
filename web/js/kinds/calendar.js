// A calendar of days (docs/027): each day a cell, darker for more, weeks as columns and
// weekdays as rows. The page's range, else the last 53 weeks; at most a year and a week.
// The pointer or the arrows show a day and its value; "Table" lists the days.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { styles } from "../ui/styles.js";
import { errorLine, seriesOf, valueText } from "./common.js";
import { partLabel } from "./labels.js";
import { dayIn } from "../core/ranges.js";

const DAY = 86_400_000;
const MAX_DAYS = 371;
/** Steps of the scale besides "nothing". */
const STEPS = 4;

const iso = (d) => d.toISOString().slice(0, 10);
const utc = (s) => new Date(`${s}T00:00:00Z`);

/** The days asked: by day, within a year and a week up to the range's end. */
export function calendarRange(range, today) {
  const to = range?.to ?? today;
  const from = range?.from && !range.all ? range.from : iso(new Date(utc(to).getTime() - (MAX_DAYS - 1) * DAY));
  const earliest = iso(new Date(utc(to).getTime() - (MAX_DAYS - 1) * DAY));
  return { from: from < earliest ? earliest : from, to };
}

export async function load(w) {
  const r = calendarRange(w.range, w.today() ?? dayIn(w.app.ctx.tz));
  const [data] = await Promise.all([w.data([["from", r.from], ["to", r.to], ["period", "day"]]), styles("analytics")]);
  return data;
}

/** Which step a value is: quarters of the largest day. */
export const step = (v, max) => (!(v > 0) || !(max > 0) ? 0 : Math.min(STEPS, Math.ceil((v / max) * STEPS)));

export function draw(w, data) {
  const [s] = seriesOf(w, data);
  if (!s) return el("p", { class: "text-muted" }, t("widget_no_data"));
  if (s.error) return errorLine(s);
  const { lang } = w.app.ctx;
  const values = s.points.map((p) => Number(p.v ?? 0));
  const max = Math.max(0, ...values);
  if (!s.points.length || max === 0) return el("p", { class: "text-muted widget-empty" }, t("widget_no_data"));
  // Monday of the first week, so rows are weekdays.
  const first = utc(s.points[0].x);
  const lead = (first.getUTCDay() + 6) % 7;
  const fmt = new Intl.DateTimeFormat(lang, { timeZone: "UTC", weekday: "short", day: "numeric", month: "long", year: "numeric" });
  const tip = el("div", { class: "chart-tip", hidden: true, role: "status" });
  const cells = [];
  for (let i = 0; i < lead; i++) cells.push(el("span", { class: "heat-cell is-out" }));
  const days = s.points.map((p, i) => {
    const cell = el("span", { class: `heat-cell is-${step(values[i], max)}` });
    cells.push(cell);
    return { cell, text: `${fmt.format(utc(p.x))}: ${valueText(p.v, s, lang)}` };
  });
  let at = -1;
  const show = (i) => {
    days[at]?.cell.classList.remove("is-at");
    at = i;
    if (i < 0) return (tip.hidden = true);
    const d = days[i];
    d.cell.classList.add("is-at");
    tip.textContent = d.text;
    tip.hidden = false;
    tip.style.left = `${Math.max(0, d.cell.offsetLeft - 60)}px`;
    tip.style.top = `${d.cell.offsetTop + 16}px`;
  };
  const grid = el("div", { class: "heat-grid" }, cells);
  grid.addEventListener("pointermove", (e) => {
    const i = days.findIndex((d) => d.cell === e.target);
    if (i >= 0 && i !== at) show(i);
  });
  const rows = el("div", { class: "heat-days", "aria-hidden": "true" }, [1, 2, 3, 4, 5, 6, 7].map((d) => el("span", {}, d % 2 ? partLabel(d, "weekday", lang).axis : "")));
  const box = el("div", { class: "heat", tabindex: "0", role: "img", "aria-label": w.def ? t("widget_calendar_label", { n: s.points.length }) : "", onpointerleave: () => show(-1), onblur: () => show(-1) }, rows, grid, tip);
  box.addEventListener("keydown", (e) => {
    const go = { ArrowLeft: at - 7, ArrowRight: at + 7, ArrowUp: at - 1, ArrowDown: at + 1, Home: 0, End: days.length - 1 }[e.key];
    if (go === undefined) return;
    e.preventDefault();
    show(Math.max(0, Math.min(days.length - 1, at < 0 ? days.length - 1 : go)));
  });
  const scale = el("span", { class: "heat-scale", "aria-hidden": "true" }, t("widget_less"), [0, 1, 2, 3, 4].map((k) => el("span", { class: `heat-cell is-${k}` })), t("widget_more"));
  const total = values.reduce((a, b) => a + b, 0);
  const active = values.filter((v) => v > 0).length;
  const foot = el("div", { class: "heat-foot" }, el("span", {}, t("widget_calendar_sum", { days: active, total: valueText(String(total), s, lang) })), scale);
  return el("div", {}, box, foot);
}
