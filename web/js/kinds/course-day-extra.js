// The quieter parts of «День» (docs/060): mistakes to review in a direction, its debts
// folded, deadlines of the workspace, and the rules of the week folded.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import { hoursText } from "./common.js";
import { daysBetween, forget, value } from "./today-data.js";
import { topicName } from "./course-day-rows.js";

const fmt = (w, iso) => formatDate(iso, w.app.ctx.lang);
const link = (w, item, text) => el("button", { type: "button", class: "btn-link", onclick: () => w.open(item.record, item.collection) }, text);

/** A part of «День»: a title with its time on a grey strip, and the rows under it. */
export function panel(title, time, ...body) {
  return el(
    "section",
    { class: "course-group" },
    el("header", { class: "course-group-head" }, el("h3", { class: "course-group-title" }, title), time ? el("span", { class: "course-group-time" }, time) : null),
    el("div", { class: "course-group-body" }, body),
  );
}

async function review(w, m, right, row) {
  for (const b of row.querySelectorAll("button")) b.disabled = true;
  try {
    const r = await api.post(w.app.store.path("/course/review"), { record: m.record.id, right });
    toast(r.fields?.fixed ? t("course_review_fixed") : t("course_review_next", { day: fmt(w, r.fields?.next_review ?? "") }));
    forget();
    w.reload();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    for (const b of row.querySelectorAll("button")) b.disabled = false;
  }
}

export function reviews(w, g) {
  if (!g.reviews.length) return null;
  const canWrite = !w.app.store.archived;
  return el(
    "div",
    { class: "course-sub" },
    el("h4", { class: "today-group-title" }, t("course_reviews", { n: g.reviews.length })),
    el(
      "ul",
      { class: "today-list" },
      g.reviews.map((m) => {
        const r = m.record;
        const row = el("li", { class: "course-item" }, link(w, m, value(r, "title") ?? r.id.slice(0, 8)), el("span", { class: "text-muted" }, fmt(w, value(r, "day") ?? "")));
        if (canWrite) {
          row.append(
            el("button", { type: "button", class: "btn btn-small", onclick: () => review(w, m, true, row) }, t("course_right")),
            el("button", { type: "button", class: "btn btn-small btn-ghost", onclick: () => review(w, m, false, row) }, t("course_wrong")),
          );
        }
        return row;
      }),
    ),
  );
}

export function debts(w, p, g) {
  if (!g.over.length && !g.behind.length) return null;
  const hours = (x) => {
    const spent = p.spent[x.record.id]?.total ?? 0;
    const planned = Number(value(x.record, "hours") ?? 0) * 3600;
    return el("span", { class: "course-hours" }, planned ? t("course_hours", { spent: hoursText(spent), planned: hoursText(planned) }) : hoursText(spent));
  };
  const list = (items, label) => (items.length ? el("div", {}, el("h4", { class: "today-group-title" }, label), el("ul", { class: "today-list" }, items.map((x) => el("li", { class: "course-item" }, link(w, x, topicName(x.record)), hours(x))))) : null);
  return el("details", { class: "course-fold", open: p.weekday === "sun" }, el("summary", {}, t("course_debts", { over: g.over.length, behind: g.behind.length })), list(g.over, t("course_over")), list(g.behind, t("course_behind")));
}

function left(days) {
  if (days < 0) return t("today_overdue", { n: -days });
  if (days === 0) return t("widget_today");
  if (days === 1) return t("widget_tomorrow");
  return t("widget_in_days", { n: days });
}

/** Deadlines of the workspace: those overdue and of the next two weeks. */
export function deadlines(w, d) {
  if (!d.deadlines.length) return null;
  const rows = d.deadlines.map((i) => {
    const day = value(i.record, "due");
    const days = day ? daysBetween(d.day, day) : null;
    return el(
      "li",
      { class: `course-item course-date${days !== null && days < 0 ? " is-overdue" : ""}` },
      link(w, i, value(i.record, "title") || i.record.id.slice(0, 8)),
      el("span", { class: "course-date-left" }, days === null ? "—" : left(days)),
      el("span", { class: "course-date-day" }, day ? fmt(w, day) : ""),
    );
  });
  return panel(t("course_deadlines"), null, el("ul", { class: "today-list" }, rows));
}

export function rules(w, p) {
  const note = p.week && value(p.week.record, "note");
  if (!note) return null;
  return el("details", { class: "course-fold" }, el("summary", {}, t("course_rules")), el("p", { class: "today-plan" }, note), link(w, p.week, t("course_open_week")));
}
