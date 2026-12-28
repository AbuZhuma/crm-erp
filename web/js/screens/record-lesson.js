// A topic of a course on its own page is a lesson (docs/083): «Start the lesson» starts the
// stopwatch on it; while it runs, the page pauses it and «Finish the lesson» writes the
// session and marks the topic done. The menu marks it done or puts it back by hand.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { todayIso } from "../ui/datepicker.js";
import { icon } from "../ui/icon.js";
import { toast } from "../ui/toast.js";
import { saveRecord } from "./record-actions.js";

const TOPIC = "core.track_item";
const SESSION = "core.practice";

export function isLesson(store, collId) {
  const c = store.collections.get(collId);
  return Boolean(c) && store.fits(c.schema, TOPIC);
}

/** The sessions table of the topic's section, or the first one the member may add to. */
function sessionsOf(store, collId) {
  const section = store.collections.get(collId)?.section_id;
  const all = [...store.collections.values()].filter((c) => !c.archived_at && store.fits(c.schema, SESSION) && store.canCollection("records.create", c.id));
  return (all.find((c) => c.section_id === section) ?? all[0])?.id ?? null;
}

/** A field by its code or by the role it plays, with where its value lives. */
function fieldOf(store, collId, code) {
  const all = store.fieldsOf(collId);
  return all.find((f) => f.id === code) ?? all.find((f) => f.role === code) ?? null;
}

function valueOf(store, r, code) {
  const f = fieldOf(store, r.collection_id, code);
  return f ? (r[f.source]?.[f.id] ?? null) : null;
}

function startFields(store, sessions, r) {
  const ids = new Set(store.fieldsOf(sessions).map((f) => f.id));
  const all = { topic_ref: r.id, direction: valueOf(store, r, "exam"), kind: "practice" };
  return Object.fromEntries(Object.entries(all).filter(([k, v]) => ids.has(k) && v !== null));
}

/** The buttons of the page's bar: start, or pause and finish while it runs. */
export function lessonButtons(app, r) {
  const { store, stopwatch } = app;
  if (r.deleted_at || store.archived || !stopwatch || !isLesson(store, r.collection_id)) return [];
  const sw = stopwatch.here;
  if (sw?.fields?.topic_ref === r.id) {
    const paused = Boolean(sw.paused_at);
    const step = paused ? "resume" : "pause";
    const label = t(paused ? "sw_resume" : "sw_pause");
    return [
      el("button", { type: "button", class: "btn btn-icon", title: label, "aria-label": label, onclick: () => stopwatch.step(step) }, icon(paused ? "play" : "pause")),
      el("button", { type: "button", class: "btn btn-primary", onclick: () => stopwatch.finish({ close: true }) }, icon("check"), t("course_finish_lesson")),
    ];
  }
  if (valueOf(store, r, "closed_on")) return [];
  const sessions = sessionsOf(store, r.collection_id);
  if (!sessions) return [];
  return [el("button", { type: "button", class: "btn btn-primary", onclick: () => stopwatch.start({ collection: sessions, fields: startFields(store, sessions, r) }) }, icon("play"), t("course_lesson"))];
}

async function setClosed(app, r, field, value, done) {
  try {
    await saveRecord(app, r, { [field.source]: { [field.id]: value } });
    toast(t(done), { kind: "success" });
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** Menu items: mark the topic done today, or back on the list of topics. */
export function lessonItems(app, r) {
  const { store } = app;
  const field = isLesson(store, r.collection_id) && fieldOf(store, r.collection_id, "closed_on");
  if (!field?.write || r.deleted_at || store.archived || !store.canCollection("records.update", r.collection_id)) return [];
  if (valueOf(store, r, "closed_on")) return [{ label: t("course_mark_back"), run: () => setClosed(app, r, field, null, "course_marked_back") }];
  return [{ label: t("course_mark_done"), run: () => setClosed(app, r, field, todayIso(), "course_marked_done") }];
}
