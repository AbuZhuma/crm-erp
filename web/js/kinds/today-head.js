// The head of «Сегодня» (docs/023): which day is shown — one back, one ahead, any from a
// calendar, back to today — and the result of the day: the share of its tasks done.
// Days ahead are a plan, without marks.

import { el } from "../core/dom.js";
import { t, language } from "../core/i18n.js";
import { openCalendar } from "../ui/datepicker.js";
import { addDays, read, setDay, shown, value, watch } from "./today-data.js";
import { icon } from "../ui/icon.js";

const LOCALES = { ru: "ru-RU", en: "en-US" };

export const load = read;

function dayTitle(iso) {
  const f = new Intl.DateTimeFormat(LOCALES[language()], { weekday: "long", day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
  const text = f.format(new Date(`${iso}T00:00:00Z`));
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function result(w, data) {
  const tasks = shown(w, data.tasks);
  const done = tasks.filter((x) => x.report && value(x.report.record, "done") === true).length;
  if (!tasks.length) return el("p", { class: "text-muted today-result" }, t("today_no_tasks"));
  const share = done / tasks.length;
  const pct = new Intl.NumberFormat(LOCALES[language()], { style: "percent", maximumFractionDigits: 0 }).format(share);
  const text = t("today_done_of", { done, all: tasks.length });
  const fill = el("span", { class: "progress-fill" });
  fill.style.width = `${(share * 100).toFixed(1)}%`;
  return el(
    "div",
    { class: "today-result" },
    el("div", { class: "widget-number" }, el("span", { class: "widget-value" }, pct), el("span", { class: "widget-change text-muted" }, text)),
    el("div", { class: "progress", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(share * 100)), "aria-label": text }, fill),
  );
}

/** One day back, one ahead, any from a calendar, back to today (also for «День»). */
export function dayNav(w, data) {
  const go = (day) => setDay(w.app, day, data.today);
  const pick = (e) => openCalendar(e.currentTarget, data.day, go);
  const isToday = data.day === data.today;
  return el(
    "div",
    { class: "today-nav" },
    el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("today_prev"), title: t("today_prev"), onclick: () => go(addDays(data.day, -1)) }, icon("chevron-left")),
    el("button", { type: "button", class: "btn btn-ghost today-day", "aria-haspopup": "dialog", title: t("today_pick"), onclick: pick }, dayTitle(data.day)),
    el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("today_next"), title: t("today_next"), onclick: () => go(addDays(data.day, 1)) }, icon("chevron-right")),
    isToday ? el("span", { class: "today-badge" }, t("today_is_today")) : el("button", { type: "button", class: "btn btn-small", onclick: () => go(data.today) }, t("today_back")),
  );
}

export function draw(w, data) {
  watch(w);
  const nav = dayNav(w, data);
  const note = data.day > data.today ? el("p", { class: "text-muted today-note" }, t("today_ahead")) : null;
  return el("div", { class: "today-head" }, nav, result(w, data), note);
}
