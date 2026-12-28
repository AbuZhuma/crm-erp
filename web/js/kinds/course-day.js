// «День» (docs/029, 060, 083): everything to do on one day, and each thing once. On top:
// the day with moving between days, the week, the nearest exams and done of planned.
// Then a group per section — a direction with its tests, lessons, lessons not done in
// time and mistakes to review, or any section with duties — in the order of the sidebar;
// then deadlines, the week's rules.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { styles } from "../ui/styles.js";
import { sectionItems } from "../screens/shell.js";
import { hoursText, optionLabel } from "./common.js";
import { daysBetween, pickedDay, read, roleValue, value, watch } from "./today-data.js";
import { dayNav } from "./today-head.js";
import { taskRows } from "./today-tasks.js";
import { addTools } from "./today-dated.js";
import { lessonRow, testRow } from "./course-day-rows.js";
import { deadlines, late, panel, reviews, rules } from "./course-day-extra.js";

export async function load(w) {
  const day = pickedDay();
  const [p, d] = await Promise.all([api.get(w.app.store.path("/course/day"), day ? [["day", day]] : []), read(w), styles("today", "course")]);
  return { p, d };
}

/** Exams and other dates ahead; tests are in their direction already. */
function exams(w, p, d) {
  return p.dates.map((i) => {
    const days = daysBetween(d.day, value(i.record, "date"));
    const when = days === 0 ? t("widget_today") : t("widget_in_days", { n: days });
    return el("button", { type: "button", class: "today-badge course-exam", title: formatDate(value(i.record, "date"), w.app.ctx.lang), onclick: () => w.open(i.record, i.collection) }, `${value(i.record, "title") ?? ""} · ${when}`);
  });
}

function weekLine(w, p) {
  if (!p.week) return p.starts ? el("span", { class: "text-muted" }, t("course_starts", { day: formatDate(p.starts, w.app.ctx.lang) })) : null;
  const r = p.week.record;
  const phase = value(r, "phase") ? optionLabel(w.app.store, p.week.collection, "phase", value(r, "phase")) : null;
  const parts = [t("course_week_n", { n: value(r, "number") }), phase, roleValue(w.app.store, p.week, "day_note")].filter(Boolean);
  return el("button", { type: "button", class: "btn-link course-week", onclick: () => w.open(r, p.week.collection) }, parts.join(" · "));
}

function progress(p) {
  if (!p.planned) return null;
  const share = Math.min(1, p.done / p.planned);
  const text = t("course_done_of", { done: hoursText(p.done), planned: hoursText(p.planned) });
  const fill = el("span", { class: "progress-fill" });
  fill.style.width = `${(share * 100).toFixed(1)}%`;
  return el(
    "div",
    { class: "course-progress" },
    el("span", { class: "course-progress-text" }, text, el("span", { class: "text-muted" }, ` · ${Math.round(share * 100)} %`)),
    el("div", { class: "progress", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": String(Math.round(share * 100)), "aria-label": text }, fill),
  );
}

function head(w, p, d) {
  const ahead = d.day > d.today ? el("p", { class: "text-muted today-note" }, t("today_ahead")) : null;
  const left = el("div", { class: "course-head-day" }, dayNav(w, d), weekLine(w, p));
  return el("div", { class: "course-head" }, el("div", { class: "course-head-row" }, left, el("div", { class: "course-exams" }, exams(w, p, d))), progress(p), ahead);
}

/** The weekend note of the week, said once: under the first test of the day if any. */
function weekendNote(w, p) {
  if (!p.week || !["sat", "sun"].includes(p.weekday)) return null;
  return roleValue(w.app.store, p.week, p.weekday === "sat" ? "sat_note" : "sun_note");
}

/** Plan groups and duties by section, in the order of the sidebar. */
function bySection(w, p, d) {
  const { store } = w.app;
  const out = new Map(p.groups.map((g) => [g.section, { g, duties: [] }]));
  for (const task of d.tasks) {
    const sec = store.collections.get(task.collection)?.section_id;
    if (!sec) continue;
    if (!out.has(sec)) out.set(sec, { g: null, duties: [] });
    out.get(sec).duties.push(task);
  }
  const order = sectionItems(store).map((s) => s.id);
  const at = (id) => (order.includes(id) ? order.indexOf(id) : order.length);
  return [...out.entries()].sort((a, b) => at(a[0]) - at(b[0]));
}

function groupNode(w, p, d, sec, { g, duties }, note) {
  const name = w.app.store.sections.get(sec)?.name ?? "";
  const rows = [];
  if (g) {
    g.tests.forEach((x) => rows.push(testRow(w, p, x, note.take())));
    g.lessons.forEach((l) => rows.push(lessonRow(w, p, g, l)));
  }
  rows.push(...taskRows(w, d, duties));
  const time = g?.planned ? t("course_group_time", { done: hoursText(g.done), planned: hoursText(g.planned) }) : null;
  return panel(name, time, g ? late(w, p, g) : null, rows.length ? el("ul", { class: "today-tasks" }, rows) : null, g ? reviews(w, g) : null);
}

/** The lesson the stopwatch runs on is marked in its row: drawn again when that changes. */
function followStopwatch(w) {
  const topic = (sw) => sw?.fields?.topic_ref ?? null;
  const was = topic(w.app.stopwatch?.here);
  w.onDestroy(w.app.store.on("stopwatch-here", (sw) => topic(sw) !== was && w.reload()));
}

export function draw(w, { p, d }) {
  watch(w);
  followStopwatch(w);
  addTools(w, d);
  const text = weekendNote(w, p);
  const note = { left: text, take() { const x = this.left; this.left = null; return x; } };
  const groups = bySection(w, p, d).map(([sec, x]) => groupNode(w, p, d, sec, x, note));
  const empty = groups.length ? null : el("p", { class: "text-muted widget-empty" }, t("course_nothing"));
  // No test took the weekend note: it stands on its own under the head.
  const alone = note.left ? el("p", { class: "course-note" }, note.left) : null;
  return el("div", { class: "course-day" }, head(w, p, d), alone, groups, empty, deadlines(w, d), rules(w, p));
}
