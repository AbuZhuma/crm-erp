// «Календарь плана» (docs/060): a month of the plan as a calendar, not a table. Weeks
// are rows with the plan's week number and a band in the colour of its phase; a day
// holds the directions studied and their hours (docs/062), then its own events (lessons by
// their date, tests, deadlines, countdowns, the weekend note). The tables it reads are the
// block's to choose: those it leaves out are not asked for (docs/083). A day
// opens «День» on that date, an event its record, a week number the week.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, language } from "../core/i18n.js";
import { styles } from "../ui/styles.js";
import { icon } from "../ui/icon.js";
import { sectionItems } from "../screens/shell.js";
import { hoursText, optionLabel } from "./common.js";
import { addDays, roleValue, value } from "./today-data.js";
import { isWidget, widgetOf } from "../core/blocks.js";

const LOCALES = { ru: "ru-RU", en: "en-US" };
const SHOWN = 3;
const PHASES = 8;

export async function load(w) {
  const month = w.state.month;
  const query = [];
  if (month) query.push(["month", month]);
  if (w.block.skip?.length) query.push(["off", w.block.skip.join(",")]);
  const [data] = await Promise.all([api.get(w.app.store.path("/course/calendar"), query), styles("course")]);
  return data;
}

function monthTitle(ym) {
  const f = new Intl.DateTimeFormat(LOCALES[language()], { month: "long", year: "numeric", timeZone: "UTC" });
  const text = f.format(new Date(`${ym}-01T00:00:00Z`));
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function shift(ym, n) {
  const d = new Date(`${ym}-01T00:00:00Z`);
  d.setUTCMonth(d.getUTCMonth() + n);
  return d.toISOString().slice(0, 7);
}

function weekdays() {
  const f = new Intl.DateTimeFormat(LOCALES[language()], { weekday: "short", timeZone: "UTC" });
  // 2024-01-01 was a Monday.
  return [...Array(7)].map((_, i) => f.format(new Date(Date.UTC(2024, 0, 1 + i))));
}

/** The page of «День», to open a day on it. */
function dayHref(store, day) {
  for (const p of store.pages.values()) {
    const has = p.blocks.some((b) => isWidget(b) && widgetOf(store, b)?.widget_kind === "core.day_plan");
    if (has) return `/w/${store.ws.id}/s/${p.section_id}?page=${p.id}&day=${day}`;
  }
  return null;
}

function tools(w, data) {
  const { store } = w.app;
  const go = (month) => ((w.state.month = month), w.reload());
  const nav = el(
    "div",
    { class: "today-nav" },
    el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("cal_prev"), title: t("cal_prev"), onclick: () => go(shift(data.month, -1)) }, icon("chevron-left")),
    el("span", { class: "today-day plan-cal-month" }, monthTitle(data.month)),
    el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("cal_next"), title: t("cal_next"), onclick: () => go(shift(data.month, 1)) }, icon("chevron-right")),
    data.today.slice(0, 7) === data.month ? null : el("button", { type: "button", class: "btn btn-small", onclick: () => go(null) }, t("cal_this_month")),
  );
  const weeks = [...store.collections.values()].find((c) => store.fits(c.schema, "core.period") && store.canCollection("records.create", c.id));
  const add = weeks && !store.archived ? el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => w.add(weeks.id, {}) }, icon("plus"), t("cal_add_week")) : null;
  w.tools(nav, add);
}

/** Phases in the order they first come, each with its own colour. */
function phases(w, data) {
  const out = new Map();
  for (const wk of data.weeks) {
    const id = value(wk.record, "phase");
    if (id && !out.has(id)) out.set(id, { n: (out.size % PHASES) + 1, label: optionLabel(w.app.store, wk.collection, "phase", id) });
  }
  return out;
}

const weekOf = (data, day) => data.weeks.find((wk) => value(wk.record, "start") <= day && value(wk.record, "end") >= day) ?? null;

function event(w, e) {
  const title = value(e.record, "title");
  const code = value(e.record, "code");
  const name = (e.kind === "lesson" && code && title ? `${code} · ${title}` : (title ?? code)) ?? e.record.id.slice(0, 8);
  const closed = e.kind === "lesson" && value(e.record, "closed_on") ? " is-closed" : "";
  return el("button", { type: "button", class: `plan-cal-event is-${e.kind}${closed}`, title: `${t(`cal_${e.kind}`)}: ${name}`, onclick: (ev) => (ev.stopPropagation(), w.open(e.record, e.collection)) }, name);
}

/** The directions studied on the day and their hours, in the order of the sidebar. */
function hours(w, data, day) {
  const plan = data.days.find((x) => x.date === day)?.plan;
  if (!plan) return null;
  const { store } = w.app;
  const order = sectionItems(store).map((s) => s.id);
  const at = (id) => (order.includes(id) ? order.indexOf(id) : order.length);
  const lines = [...plan].sort((a, b) => at(a.section) - at(b.section)).map((h) => {
    const name = store.sections.get(h.section)?.name ?? "";
    return el("div", { class: "plan-cal-hours", title: `${name}: ${hoursText(h.secs)}` }, el("span", {}, name), el("span", { class: "plan-cal-hours-n" }, hoursText(h.secs)));
  });
  return el("div", { class: "plan-cal-plan" }, lines);
}

function dayCell(w, data, day, colours) {
  const wk = weekOf(data, day);
  // Lessons last: a test or an exam is never hidden behind them.
  const events = data.events.filter((e) => e.date === day).sort((a, b) => (a.kind === "lesson") - (b.kind === "lesson"));
  const weekday = new Date(`${day}T00:00:00Z`).getUTCDay();
  const note = wk && (weekday === 6 ? roleValue(w.app.store, wk, "sat_note") : weekday === 0 ? roleValue(w.app.store, wk, "sun_note") : null);
  const list = events.slice(0, SHOWN).map((e) => event(w, e));
  if (events.length > SHOWN) list.push(el("span", { class: "plan-cal-more" }, t("cal_more", { n: events.length - SHOWN })));
  // Said once: a test of the day says the same as the weekend note.
  if (note && !events.some((e) => e.kind === "test")) list.push(el("span", { class: "plan-cal-note", title: note }, note));
  const phase = wk && colours.get(value(wk.record, "phase"));
  const cls = ["plan-cal-day", day.slice(0, 7) === data.month ? null : "is-other", wk ? null : "is-off", day === data.today ? "is-today" : null, phase ? `plan-cal-phase-${phase.n}` : null].filter(Boolean).join(" ");
  const href = dayHref(w.app.store, day);
  const num = Number(day.slice(8));
  const open = href ? () => w.app.router.go(href) : null;
  return el("div", { class: cls, role: href ? "link" : null, tabindex: href ? "0" : null, onclick: open, onkeydown: (e) => open && e.key === "Enter" && open() }, el("span", { class: "plan-cal-num" }, String(num)), hours(w, data, day), list);
}

function weekLabel(w, data, monday, colours) {
  const covering = data.weeks.filter((wk) => value(wk.record, "start") <= addDays(monday, 6) && value(wk.record, "end") >= monday);
  if (!covering.length) return el("div", { class: "plan-cal-week is-off" });
  const main = covering[covering.length - 1];
  const phase = colours.get(value(main.record, "phase"));
  return el(
    "div",
    { class: `plan-cal-week${phase ? ` plan-cal-phase-${phase.n}` : ""}` },
    covering.map((wk) => el("button", { type: "button", class: "btn-link plan-cal-week-n", title: roleValue(w.app.store, wk, "day_note") ?? "", onclick: () => w.open(wk.record, wk.collection) }, t("cal_week_n", { n: value(wk.record, "number") }))),
  );
}

export function draw(w, data) {
  w.state.month = data.month;
  tools(w, data);
  const colours = phases(w, data);
  const cells = [el("div", { class: "plan-cal-head" }), ...weekdays().map((d) => el("div", { class: "plan-cal-head" }, d))];
  for (let monday = data.from; monday <= data.to; monday = addDays(monday, 7)) {
    cells.push(weekLabel(w, data, monday, colours));
    for (let i = 0; i < 7; i += 1) cells.push(dayCell(w, data, addDays(monday, i), colours));
  }
  const legend = colours.size ? el("ul", { class: "plan-cal-legend" }, [...colours.values()].map((p) => el("li", { class: `plan-cal-phase-${p.n}` }, p.label))) : null;
  const empty = data.weeks.length ? null : el("p", { class: "text-muted" }, t("cal_no_weeks"));
  return el("div", { class: "plan-cal" }, el("div", { class: "plan-cal-grid" }, cells), legend, empty);
}
