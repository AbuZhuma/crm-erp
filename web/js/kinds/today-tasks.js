// Tasks of «Сегодня» (docs/023): the schedule — tasks with a start, in order, the block
// going on now marked — and the duties without a time. A task is marked in one click;
// when the table of reports has fields of its own, the mark opens a form. "▶" starts the
// stopwatch at the task. Days ahead are a plan: nothing to mark or time.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { RecordForm } from "../ui/form.js";
import { openDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";
import { icon } from "../ui/icon.js";
import { mark, read, shown, value, watch } from "./today-data.js";

export const load = read;

/** Fields a report always has, and those it takes from its task. */
const BASE = new Set(["task", "day", "done", "fact"]);

/** Where a report of the task goes: its own, else a report table of its section first. */
function reportTable(store, data, task) {
  if (task.report) return task.report.collection;
  const list = data.sources.filter((s) => s.role === "report");
  const sec = store.collections.get(task.collection)?.section_id;
  return (list.find((s) => store.collections.get(s.collection)?.section_id === sec) ?? list[0])?.collection ?? null;
}

/** Fields of the report form: what a person writes, not what comes from the task. */
function formFields(store, reportColl, taskColl) {
  const own = store.fieldsOf(taskColl);
  return store.fieldsOf(reportColl).filter((f) => f.write && !["task", "day"].includes(f.id) && (BASE.has(f.id) || !own.some((o) => o.id === f.id && o.type === f.type)));
}

async function reportForm(w, data, task, coll, done) {
  const { store, ctx } = w.app;
  const fields = formFields(store, coll, task.collection);
  const before = task.report?.record.fields ?? {};
  const form = new RecordForm(fields, null, ctx, { start: { ...before, done } });
  const error = el("div", { class: "field-error", role: "alert" });
  const name = value(task.record, "title") ?? "";
  await openDialog({
    title: t("today_report_of", { name }),
    body: el("div", {}, form.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("save"),
        primary: true,
        run: async () => {
          const values = form.collect();
          if (!values) return false;
          const sent = { ...values.fields };
          // A value taken away is sent as empty.
          for (const f of fields) if (!(f.id in sent) && before[f.id] !== null && before[f.id] !== undefined) sent[f.id] = null;
          try {
            await mark(w, task, data.day, sent);
            return true;
          } catch (e) {
            if (!form.showServerError(e)) error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

/** "▶": time the task with the stopwatch in the top bar; on its day only. */
function playButton(w, data, task, name) {
  const { store } = w.app;
  if (data.day !== data.today || store.archived || !w.app.stopwatch) return null;
  const sessions = [...store.collections.values()].some((c) => store.fits(c.schema, "today.session") && store.canCollection("records.create", c.id));
  if (!sessions) return null;
  const label = t("sw_play", { name });
  return el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small today-play", title: label, "aria-label": label, onclick: () => w.app.stopwatch.start({ task: task.record.id }) }, icon("play"));
}

function row(w, data, task, canMark, timed) {
  const { store } = w.app;
  const r = task.record;
  const report = task.report?.record ?? null;
  const done = report ? value(report, "done") === true : false;
  const start = value(r, "start");
  const end = value(r, "end");
  const now = data.day === data.today && start && start <= data.now && end && data.now < end;
  const coll = canMark ? reportTable(store, data, task) : null;
  const withForm = coll && formFields(store, coll, task.collection).some((f) => !BASE.has(f.id));
  const name = value(r, "title") || r.id.slice(0, 8);
  const box = el("input", {
    type: "checkbox",
    checked: done,
    disabled: !coll,
    "aria-label": t("today_mark", { name }),
    onchange: async () => {
      if (box.checked && withForm) {
        box.checked = false;
        return reportForm(w, data, task, coll, true);
      }
      box.disabled = true;
      try {
        await mark(w, task, data.day, { done: box.checked });
      } catch (e) {
        box.checked = !box.checked;
        box.disabled = false;
        toast(errorText(e), { kind: "error" });
      }
    },
  });
  const plan = value(r, "plan");
  const fact = report ? value(report, "fact") : null;
  return el(
    "li",
    { class: `today-task${now ? " is-now" : ""}${done ? " is-done" : ""}` },
    box,
    el(
      "div",
      { class: "today-task-main" },
      el(
        "div",
        { class: "today-task-line" },
        timed ? el("span", { class: "today-time" }, end ? `${start}–${end}` : start) : null,
        el("button", { type: "button", class: "btn-link today-task-title", onclick: () => w.open(r, task.collection) }, name),
        now ? el("span", { class: "today-badge" }, t("today_now")) : null,
      ),
      plan ? el("p", { class: "today-plan text-muted" }, plan) : null,
      fact ? el("p", { class: "today-fact" }, fact) : null,
    ),
    playButton(w, data, task, name),
    coll ? el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => reportForm(w, data, task, coll, done || !report) }, t("today_report")) : null,
  );
}

/** The rows of `tasks` of the day, for this block and for «День» (docs/060). */
export function taskRows(w, data, tasks, timed = false) {
  const { store } = w.app;
  const reports = data.sources.filter((s) => s.role === "report");
  const canMark = (task) => {
    if (data.day > data.today || store.archived) return false;
    if (task.report) return store.canCollection("records.update", task.report.collection);
    return reports.some((s) => s.create);
  };
  return tasks.map((task) => row(w, data, task, canMark(task), timed));
}

export function draw(w, data) {
  watch(w);
  const timed = w.def.widget_kind === "today.timeline";
  const list = shown(w, data.tasks).filter((x) => Boolean(value(x.record, "start")) === timed);
  if (!list.length) return el("p", { class: "text-muted widget-empty" }, t(timed ? "today_no_schedule" : "today_no_duties"));
  return el("ul", { class: `today-tasks${timed ? " is-timed" : ""}` }, taskRows(w, data, list, timed));
}
