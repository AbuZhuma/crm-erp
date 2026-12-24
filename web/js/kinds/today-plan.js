// Plan and fact of duties (docs/027): over the page's range (this week without one),
// how many duties were planned, done and missed, today's still open, a bar of done by
// direction, and the misses themselves — a click opens the task.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { styles } from "../ui/styles.js";
import { optionLabel } from "./labels.js";

const DAY = 86_400_000;
const MAX_DAYS = 400;

const iso = (d) => d.toISOString().slice(0, 10);

/** The days asked: the page's range, at most 400 days up to its end; none is this week. */
export function planRange(range) {
  if (!range?.to || range.all) return [];
  const to = range.to;
  const earliest = iso(new Date(new Date(`${to}T00:00:00Z`).getTime() - (MAX_DAYS - 1) * DAY));
  const from = range.from && range.from > earliest ? range.from : earliest;
  return [["from", from], ["to", to]];
}

export async function load(w) {
  const [data] = await Promise.all([api.get(w.app.store.path("/today/plan"), planRange(w.range)), styles("analytics")]);
  return data;
}

const count = (n, label, cls = "") => el("div", { class: `plan-count${cls}` }, el("b", {}, String(n)), el("span", {}, label));

export function draw(w, p) {
  const { lang } = w.app.ctx;
  const { store } = w.app;
  if (!p.planned) return el("p", { class: "text-muted widget-empty" }, t("plan_none"));
  const pct = new Intl.NumberFormat(lang, { style: "percent", maximumFractionDigits: 0 }).format(p.done / p.planned);
  const counts = el(
    "div",
    { class: "plan-counts" },
    count(`${p.done} / ${p.planned}`, t("plan_done", { p: pct })),
    count(p.missed_count, t("plan_missed"), p.missed_count ? " is-missed" : ""),
    p.pending ? count(p.pending, t("plan_pending")) : null,
  );
  const groups = p.groups.length > 1
    ? el(
        "ul",
        { class: "shares" },
        p.groups.map((g) => {
          const fill = el("span", { class: "share-fill chart-series-1" });
          fill.style.width = `${((g.done / Math.max(1, g.planned)) * 100).toFixed(1)}%`;
          const name = g.key === null ? t("plan_no_group") : optionLabel(store, g.collection, p.by, g.key);
          return el("li", { class: "share-row" }, el("span", { class: "share-name", title: name }, name), el("span", { class: "share-bar" }, fill), el("span", { class: "share-value" }, `${g.done} / ${g.planned}`));
        }),
      )
    : null;
  const missed = p.missed.length
    ? el(
        "ul",
        { class: "plan-missed", "aria-label": t("plan_missed") },
        p.missed.map((m) => el("li", {}, el("time", { datetime: m.day }, formatDate(m.day, lang)), el("button", { type: "button", class: "btn-link", onclick: () => w.open({ id: m.task }, m.collection) }, m.title || m.task.slice(0, 8)))),
      )
    : null;
  return el("div", { class: "plan" }, counts, groups, missed);
}
