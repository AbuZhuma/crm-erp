// Rows of «День» (docs/060, 083): a lesson of the day and a test of the day. A lesson is
// its topic: it opens on its own page; "▶" starts the stopwatch on it, and «Finish» in the
// top bar writes the session and marks the topic done, so the row is struck through.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDate } from "../core/format.js";
import { toast } from "../ui/toast.js";
import { icon } from "../ui/icon.js";
import { linkOf } from "../fields/text.js";
import { hoursText } from "./common.js";
import { forget, value } from "./today-data.js";
import { recordPath } from "../screens/record-link.js";

export function topicName(r) {
  const code = value(r, "code");
  const title = value(r, "title") ?? r.id.slice(0, 8);
  return code ? `${code} · ${title}` : title;
}

const link = (w, item, text, cls = "btn-link") => el("button", { type: "button", class: cls, onclick: () => w.open(item.record, item.collection) }, text);

/** A lesson's topic opens on its own page, its notebook ready (docs/081). */
function topicLink(w, item) {
  const href = recordPath(w.app.store, item.collection, item.record.id);
  if (!href) return link(w, item, topicName(item.record), "btn-link course-topic");
  return el("a", { class: "course-topic", href }, topicName(item.record));
}

/** Only the fields the sessions table has. */
function known(store, coll, fields) {
  const ids = new Set(store.fieldsOf(coll).map((f) => f.id));
  return Object.fromEntries(Object.entries(fields).filter(([k, v]) => ids.has(k) && v !== null && v !== undefined));
}

/** What a session of a lesson says besides its time. */
export function lessonFields(store, sessions, topic) {
  return known(store, sessions, { topic_ref: topic.record.id, direction: value(topic.record, "exam"), kind: "practice" });
}

async function changed(w) {
  forget();
  w.reload();
}

/** "▶": the lesson starts; the stopwatch appears in the top bar. */
function play(w, p, g, l) {
  const { app } = w;
  if (l.closed || p.day !== p.today || app.store.archived || !app.stopwatch || !g.sessions) return null;
  const running = app.stopwatch.here?.fields?.topic_ref === l.record.id;
  if (running) return el("span", { class: "course-running", title: t("course_running") }, icon("timer"));
  const label = t("course_start_lesson", { name: topicName(l.record) });
  const fields = lessonFields(app.store, g.sessions, l);
  return el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small today-play", title: label, "aria-label": label, onclick: () => app.stopwatch.start({ collection: g.sessions, fields }) }, icon("play"));
}

/** The right column of a row: its time, and ▶ or a place kept for it so times line up. */
function side(time, done, button) {
  return el("div", { class: "course-side" }, el("span", { class: `course-mins${done ? " is-done" : ""}` }, time), el("span", { class: "course-play" }, button));
}

/** Time of a row: what is planned, or done of planned once started. */
export function timeText(done, planned) {
  if (done > 0 && done < planned) return t("course_group_time", { done: hoursText(done), planned: hoursText(planned) });
  return hoursText(planned);
}

/** The search link of a topic, when its table has one. */
function search(w, l) {
  const f = w.app.store.fieldFor(l.collection, "search");
  const href = f && linkOf(f, value(l.record, f.id));
  return href ? el("a", { class: "btn btn-ghost btn-small", href, target: "_blank", rel: "noopener noreferrer" }, title(f.title)) : null;
}

/** A lesson; `late` says the day it was meant for. */
export function lessonRow(w, p, g, l, late = false) {
  const date = late ? w.app.store.fieldFor(l.collection, "date") : null;
  const when = date && value(l.record, date.id);
  return el(
    "li",
    { class: `today-task course-row course-lesson${l.closed ? " is-done" : ""}` },
    el(
      "div",
      { class: "today-task-main" },
      el("div", { class: "course-topic-line" }, topicLink(w, l), l.closed ? el("span", { class: "today-badge" }, t("course_lesson_done")) : null),
      when ? el("p", { class: "today-plan text-muted" }, t("course_late_from", { day: formatDate(when, w.app.ctx.lang) })) : null,
      l.closed ? null : search(w, l),
    ),
    side(timeText(l.done, l.planned), l.closed, play(w, p, g, l)),
  );
}

async function weak(w, test, button) {
  button.disabled = true;
  try {
    const list = await api.post(w.app.store.path("/course/weak"), { test: test.record.id });
    toast(list.length ? t("course_weak_done", { list: list.map((x) => `${x.title ?? x.topic.slice(0, 8)} (${x.mistakes})`).join(", ") }) : t("course_weak_none"));
    await changed(w);
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  } finally {
    button.disabled = false;
  }
}

/** A test of the day; `note` is the weekend note of the week, said once, here. */
export function testRow(w, p, x, note) {
  const { store } = w.app;
  const r = x.record;
  const name = value(r, "title") ?? value(r, "code") ?? r.id.slice(0, 8);
  let analyse = null;
  if (p.day <= p.today && !store.archived) {
    analyse = el("button", { type: "button", class: "btn btn-small", title: t("course_weak_hint") }, t("course_weak"));
    analyse.addEventListener("click", () => weak(w, x, analyse));
  }
  const minutes = value(r, "minutes");
  return el(
    "li",
    { class: "today-task course-row course-test" },
    el(
      "div",
      { class: "today-task-main" },
      el("div", { class: "today-task-line" }, el("span", { class: "today-badge" }, t("course_test")), link(w, x, name, "btn-link today-task-title")),
      note ? el("p", { class: "today-plan text-muted" }, note) : null,
      analyse ? el("div", { class: "course-tools" }, analyse) : null,
    ),
    side(minutes ? hoursText(minutes * 60) : "", false, null),
  );
}
