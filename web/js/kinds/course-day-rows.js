// Rows of «День» (docs/060): a test of the day and a slot of the day template. A mark on
// a slot writes a session for the minutes left, so the time counts everywhere; taken
// back, it deletes the slot's sessions of the day (with undo). "▶" times the slot.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import { icon } from "../ui/icon.js";
import { createRecord, deleteRecords, saveRecord } from "../screens/record-actions.js";
import { linkOf } from "../fields/text.js";
import { hoursText } from "./common.js";
import { forget, value } from "./today-data.js";
import { recordPath } from "../screens/record-link.js";

/** The least a session may last. */
const MIN_SECS = 60;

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
  return el("a", { class: "btn-link course-topic", href }, topicName(item.record));
}

/** Only the fields the sessions table has. */
function known(store, coll, fields) {
  const ids = new Set(store.fieldsOf(coll).map((f) => f.id));
  return Object.fromEntries(Object.entries(fields).filter(([k, v]) => ids.has(k) && v !== null && v !== undefined));
}

/** What a session of this slot says besides its time. */
function sessionFields(slot, topic) {
  return {
    slot: slot.record.id,
    topic_ref: topic?.record.id ?? null,
    direction: value(slot.record, "direction") ?? (topic ? value(topic.record, "exam") : null),
    kind: "practice",
  };
}

/** The start of a session marked now, or at noon of a past day; never before the day. */
function startOf(day, today, secs) {
  if (day !== today) return new Date(`${day}T12:00:00`).toISOString();
  const midnight = new Date(`${day}T00:00:00`).getTime();
  return new Date(Math.max(midnight, Date.now() - secs * 1000)).toISOString();
}

async function changed(w) {
  forget();
  w.reload();
}

async function markSlot(w, p, g, s, on) {
  const { app } = w;
  const planned = (value(s.record, "minutes") ?? 0) * 60;
  if (on) {
    const secs = Math.max(MIN_SECS, planned - s.done);
    const fields = known(app.store, g.sessions, { ...sessionFields(s, s.topic), start: startOf(p.day, p.today, secs), duration: secs });
    await createRecord(app, g.sessions, { fields });
  } else {
    await deleteRecords(app, s.sessions);
  }
  await changed(w);
}

async function closeTopic(w, p, topic, button) {
  const { app } = w;
  button.disabled = true;
  const ids = new Set(app.store.fieldsOf(topic.collection).map((f) => f.id));
  const fields = { status: "closed" };
  if (ids.has("closed_on")) fields.closed_on = p.day;
  if (ids.has("closed_how")) fields.closed_how = "criterion";
  try {
    await saveRecord(app, topic.record, { fields });
    toast(t("course_topic_closed", { name: topicName(topic.record) }), { kind: "success" });
    await changed(w);
  } catch (e) {
    button.disabled = false;
    toast(errorText(e), { kind: "error" });
  }
}

function checkbox(label, checked, disabled, run) {
  const box = el("input", { type: "checkbox", checked, disabled, "aria-label": label });
  box.addEventListener("change", async () => {
    box.disabled = true;
    try {
      await run(box.checked);
    } catch (e) {
      box.checked = !box.checked;
      toast(errorText(e), { kind: "error" });
    } finally {
      box.disabled = false;
    }
  });
  return box;
}

function play(w, p, g, s) {
  const { app } = w;
  if (p.day !== p.today || app.store.archived || !app.stopwatch || !g.sessions) return null;
  const name = value(s.record, "title") ?? "";
  const label = t("sw_play", { name });
  const fields = known(app.store, g.sessions, sessionFields(s, s.topic));
  return el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small today-play", title: label, "aria-label": label, onclick: () => app.stopwatch.start({ collection: g.sessions, fields }) }, icon("play"));
}

/** The item's detail and search link, what comes next, the slot's note and «closed»: folded away. */
function more(w, p, s) {
  const topic = s.topic;
  const lines = [];
  if (topic) {
    const field = w.app.store.fieldFor(topic.collection, "detail");
    const detail = field && value(topic.record, field.id);
    if (detail) lines.push(el("p", { class: "today-plan" }, `${title(field.title)}: ${detail}`));
    const spent = p.spent[topic.record.id]?.total ?? 0;
    const hours = Number(value(topic.record, "hours") ?? 0) * 3600;
    if (hours) lines.push(el("p", { class: `today-plan course-hours${spent >= hours ? " is-over" : ""}` }, t("course_topic_hours", { spent: hoursText(spent), planned: hoursText(hours) })));
  }
  if (s.next) lines.push(el("p", { class: "today-plan" }, t("course_next"), " ", link(w, s.next, topicName(s.next.record))));
  const tools = [];
  const search = topic && w.app.store.fieldFor(topic.collection, "search");
  const href = search && linkOf(search, value(topic.record, search.id));
  if (href) tools.push(el("a", { class: "btn btn-ghost btn-small", href, target: "_blank", rel: "noopener noreferrer" }, title(search.title)));
  if (topic && !w.app.store.archived && w.app.store.canCollection("records.update", topic.collection)) {
    const b = el("button", { type: "button", class: "btn btn-small" }, icon("check"), t("course_close_topic"));
    b.addEventListener("click", () => closeTopic(w, p, topic, b));
    tools.push(b);
  }
  if (tools.length) lines.push(el("div", { class: "course-tools" }, tools));
  if (!lines.length) return null;
  return el("details", { class: "course-more" }, el("summary", {}, t("course_more")), lines);
}

/** Time of a row: what is planned, or done of planned once started. */
export function timeText(done, planned) {
  if (done > 0 && done < planned) return t("course_group_time", { done: hoursText(done), planned: hoursText(planned) });
  return hoursText(planned);
}

/** The right column of a row: its time, and ▶ or a place kept for it so times line up. */
function side(time, done, button) {
  return el("div", { class: "course-side" }, el("span", { class: `course-mins${done ? " is-done" : ""}` }, time), el("span", { class: "course-play" }, button));
}

export function slotRow(w, p, g, s) {
  const { store } = w.app;
  const r = s.record;
  const planned = (value(r, "minutes") ?? 0) * 60;
  const done = planned > 0 && s.done >= planned;
  const name = value(r, "title") ?? "";
  const canMark = p.day <= p.today && !store.archived && g.sessions && store.canCollection("records.create", g.sessions) && (s.sessions.length || !done);
  const box = checkbox(t("today_mark", { name }), done, !canMark, (on) => markSlot(w, p, g, s, on));
  const note = value(r, "note");
  return el(
    "li",
    { class: `today-task course-row${done ? " is-done" : ""}` },
    box,
    el(
      "div",
      { class: "today-task-main" },
      el("span", { class: "today-task-title" }, name),
      s.topic ? el("div", { class: "course-topic-line" }, topicLink(w, s.topic)) : null,
      note ? el("p", { class: "today-plan text-muted" }, note) : null,
      more(w, p, s),
    ),
    side(timeText(s.done, planned), done, play(w, p, g, s)),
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
  const done = value(r, "status") === "done";
  const name = value(r, "title") ?? value(r, "code") ?? r.id.slice(0, 8);
  const canMark = p.day <= p.today && !store.archived && store.canCollection("records.update", x.collection);
  const box = checkbox(t("today_mark", { name }), done, !canMark, async (on) => {
    await saveRecord(w.app, r, { fields: { status: on ? "done" : "todo" } });
    await changed(w);
  });
  let analyse = null;
  if (done && canMark) {
    analyse = el("button", { type: "button", class: "btn btn-small", title: t("course_weak_hint") }, t("course_weak"));
    analyse.addEventListener("click", () => weak(w, x, analyse));
  }
  const minutes = value(r, "minutes");
  return el(
    "li",
    { class: `today-task course-row course-test${done ? " is-done" : ""}` },
    box,
    el(
      "div",
      { class: "today-task-main" },
      el("div", { class: "today-task-line" }, el("span", { class: "today-badge" }, t("course_test")), link(w, x, name, "btn-link today-task-title")),
      note ? el("p", { class: "today-plan text-muted" }, note) : null,
      analyse ? el("div", { class: "course-tools" }, analyse) : null,
    ),
    side(minutes ? hoursText(minutes * 60) : "", done, null),
  );
}
