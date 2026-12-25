// «План дня» (docs/029): the week of the day and its slots, each with the next topic of
// its track — planned and done minutes, the topic's hours, the criterion, a YouTube
// search and "▶" for the stopwatch on that topic. Then the day's tests ("Разобрать"
// sets the weakest topics to repeat), mistakes due for review (right / wrong) and the
// debts: topics over their hours or behind their week, opened on Sunday.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import { icon } from "../ui/icon.js";
import { styles } from "../ui/styles.js";
import { hoursText, optionLabel } from "./common.js";
import { pickedDay, value } from "./today-data.js";

/** Video above this share of a topic's time is flagged (the plan says 30–40 %). */
const VIDEO_MAX = 0.4;

export async function load(w) {
  const day = pickedDay();
  const [data] = await Promise.all([api.get(w.app.store.path("/course/day"), day ? [["day", day]] : []), styles("today", "course")]);
  return data;
}

const fmtDate = (w, iso) => formatDate(iso, w.app.ctx.lang);
const short = (w, iso) => fmtDate(w, iso).slice(0, 5);

function topicName(r) {
  const code = value(r, "code");
  const title = value(r, "title") ?? r.id.slice(0, 8);
  return code ? `${code} · ${title}` : title;
}

function openButton(w, item, text, cls = "btn-link") {
  return el("button", { type: "button", class: cls, onclick: () => w.open(item.record, item.collection) }, text);
}

function head(w, p) {
  const { store } = w.app;
  const c = p.counts;
  const progress = c.all ? el("span", { class: "today-badge" }, t("course_progress", { closed: c.closed, all: c.all })) : null;
  const repeat = c.repeat ? el("span", { class: "today-badge" }, t("course_repeat_n", { n: c.repeat })) : null;
  if (!p.week) {
    const text = p.starts ? t("course_starts", { day: fmtDate(w, p.starts) }) : t("course_no_week");
    return el("div", { class: "course-head" }, el("span", { class: "today-day" }, text), progress);
  }
  const r = p.week.record;
  const phase = value(r, "phase") ? optionLabel(store, p.week.collection, "phase", value(r, "phase")) : null;
  return el(
    "div",
    { class: "course-head" },
    el("span", { class: "today-day" }, t("course_week", { n: value(r, "number"), from: short(w, value(r, "start")), to: short(w, value(r, "end")) })),
    phase ? el("span", { class: "text-muted" }, phase) : null,
    value(r, "daily") ? el("span", { class: "text-muted" }, value(r, "daily")) : null,
    progress,
    repeat,
  );
}

/** "▶": the stopwatch on this topic, its session tagged with the topic. */
function play(w, p, slot, topic) {
  const { store } = w.app;
  if (p.day !== p.today || store.archived || !w.app.stopwatch || !p.sessions) return null;
  const fields = { topic_ref: topic.record.id, kind: "practice" };
  const direction = value(slot.record, "direction") ?? value(topic.record, "exam");
  if (direction) fields.direction = direction;
  const label = t("sw_play", { name: topicName(topic.record) });
  return el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small today-play", title: label, "aria-label": label, onclick: () => w.app.stopwatch.start({ collection: p.sessions, fields }) }, icon("play"));
}

function youtube(topic) {
  const q = value(topic.record, "youtube");
  if (!q) return null;
  const href = `https://www.youtube.com/results?search_query=${encodeURIComponent(q)}`;
  return el("a", { class: "btn-link course-link", href, target: "_blank", rel: "noopener noreferrer" }, t("course_youtube"));
}

/** The topic's hours: spent of planned, and the video share when it is too much. */
function hours(p, topic) {
  const s = p.spent[topic.record.id] ?? { total: 0, video: 0 };
  const planned = Number(value(topic.record, "hours") ?? 0) * 3600;
  const parts = [planned ? t("course_hours", { spent: hoursText(s.total), planned: hoursText(planned) }) : hoursText(s.total)];
  const out = [el("span", { class: `course-hours${planned && s.total >= planned ? " is-over" : ""}` }, parts[0])];
  if (s.total && s.video / s.total > VIDEO_MAX) out.push(el("span", { class: "course-warn" }, t("course_video", { p: Math.round((s.video / s.total) * 100) })));
  return out;
}

function slotRow(w, p, s) {
  const r = s.record;
  const planned = value(r, "minutes") ?? 0;
  const done = Math.round(s.done_today / 60);
  const topic = s.topic;
  const mins = el("div", { class: `course-mins${topic && done >= planned ? " is-done" : ""}` }, topic ? `${done} / ${planned}` : String(planned), el("small", {}, t("dur_m")));
  const lines = [el("div", { class: "today-task-line" }, el("span", { class: "course-slot" }, value(r, "title") ?? ""), topic ? play(w, p, s, topic) : null)];
  if (topic) {
    lines.push(el("div", { class: "today-task-line" }, openButton(w, topic, topicName(topic.record), "btn-link today-task-title"), ...hours(p, topic), youtube(topic)));
    const mastery = value(topic.record, "mastery");
    if (mastery) lines.push(el("p", { class: "today-plan text-muted" }, t("course_mastery", { text: mastery })));
  } else if (value(r, "track")) {
    lines.push(el("p", { class: "today-plan text-muted" }, t("course_track_done")));
  } else if (p.reviews.length) {
    lines.push(el("p", { class: "today-plan text-muted" }, t("course_reviews_below", { n: p.reviews.length })));
  }
  if (s.next) lines.push(el("p", { class: "today-plan text-muted" }, t("course_next"), " ", openButton(w, s.next, topicName(s.next.record))));
  if (value(r, "note")) lines.push(el("p", { class: "today-plan" }, value(r, "note")));
  return el("li", { class: "today-task course-row" }, mins, el("div", { class: "today-task-main" }, ...lines));
}

async function weak(w, test, button) {
  button.disabled = true;
  try {
    const list = await api.post(w.app.store.path("/course/weak"), { test: test.record.id });
    toast(list.length ? t("course_weak_done", { list: list.map((x) => `${x.title ?? x.topic.slice(0, 8)} (${x.mistakes})`).join(", ") }) : t("course_weak_none"));
    w.reload();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  } finally {
    button.disabled = false;
  }
}

function tests(w, p) {
  if (!p.tests.length) return null;
  const { store } = w.app;
  const canWrite = !store.archived;
  return section(
    t("course_tests"),
    p.tests.map((x) => {
      const r = x.record;
      const status = value(r, "status");
      const btn = canWrite ? el("button", { type: "button", class: "btn btn-small", title: t("course_weak_hint") }, t("course_weak")) : null;
      if (btn) btn.addEventListener("click", () => weak(w, x, btn));
      return el(
        "li",
        { class: "course-item" },
        openButton(w, x, value(r, "title") ?? value(r, "code") ?? r.id.slice(0, 8)),
        value(r, "minutes") ? el("span", { class: "text-muted" }, `${value(r, "minutes")} ${t("dur_m")}`) : null,
        status ? el("span", { class: "today-badge" }, optionLabel(store, x.collection, "status", status)) : null,
        btn,
      );
    }),
  );
}

async function review(w, m, right, row) {
  for (const b of row.querySelectorAll("button")) b.disabled = true;
  try {
    const r = await api.post(w.app.store.path("/course/review"), { record: m.record.id, right });
    toast(r.fields?.fixed ? t("course_review_fixed") : t("course_review_next", { day: fmtDate(w, r.fields?.next_review ?? "") }));
    w.reload();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    for (const b of row.querySelectorAll("button")) b.disabled = false;
  }
}

function reviews(w, p) {
  if (!p.reviews.length) return null;
  const canWrite = !w.app.store.archived;
  return section(
    t("course_reviews", { n: p.reviews.length }),
    p.reviews.map((m) => {
      const r = m.record;
      const row = el("li", { class: "course-item" });
      row.append(
        openButton(w, m, value(r, "title") ?? r.id.slice(0, 8)),
        el("span", { class: "text-muted" }, fmtDate(w, value(r, "day") ?? "")),
        value(r, "streak") ? el("span", { class: "today-badge" }, t("course_streak", { n: value(r, "streak") })) : null,
      );
      if (canWrite) {
        row.append(
          el("button", { type: "button", class: "btn btn-small", onclick: () => review(w, m, true, row) }, t("course_right")),
          el("button", { type: "button", class: "btn btn-small btn-ghost", onclick: () => review(w, m, false, row) }, t("course_wrong")),
        );
      }
      return row;
    }),
  );
}

function debts(w, p) {
  if (!p.over.length && !p.behind.length) return null;
  const list = (items, label) =>
    items.length
      ? el(
          "div",
          {},
          el("h3", { class: "today-group-title" }, label),
          el("ul", { class: "today-list" }, items.map((x) => el("li", { class: "course-item" }, openButton(w, x, topicName(x.record)), ...hours(p, x)))),
        )
      : null;
  const body = el("div", { class: "today-groups" }, list(p.over, t("course_over")), list(p.behind, t("course_behind")));
  const summary = el("summary", {}, t("course_debts", { over: p.over.length, behind: p.behind.length }));
  return el("details", { class: "course-debts", open: p.weekday === "sun" }, summary, body);
}

function section(title, items) {
  return el("div", { class: "course-section" }, el("h3", { class: "today-group-title" }, title), el("ul", { class: "today-list" }, items));
}

export function draw(w, p) {
  const week = p.week?.record;
  const sunday = p.weekday === "sun" && week ? [value(week, "sunday")].filter(Boolean) : [];
  const saturday = p.weekday === "sat" && week ? [value(week, "saturday")].filter(Boolean) : [];
  const slots = p.slots.length
    ? el("ol", { class: "today-tasks course-slots" }, p.slots.map((s) => slotRow(w, p, s)))
    : p.week
      ? el("p", { class: "text-muted" }, t("course_no_slots"))
      : null;
  return el(
    "div",
    { class: "course-day" },
    head(w, p),
    [...sunday, ...saturday].map((text) => el("p", { class: "course-note" }, text)),
    slots,
    tests(w, p),
    reviews(w, p),
    debts(w, p),
  );
}
