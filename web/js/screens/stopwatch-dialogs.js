// The stopwatch's dialogs (docs/027): start at a task of today or with just a direction;
// the running one — another task, a note, thrown away; the stop — the time (it can be
// corrected), a note, "the task is done". Loaded on first use.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { get, patch, post } from "../core/api.js";
import { errorText } from "../core/errors.js";
import { formatDuration } from "../core/format.js";
import { LONG_SECONDS } from "../core/clock.js";
import { openDialog } from "../ui/dialog.js";
import { RecordForm } from "../ui/form.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { durationUnits } from "../fields/number.js";

/** Fields the stopwatch fills itself. */
const OWN = ["task", "start", "end", "duration"];
const SESSION = "today.session";

const errorLine = () => el("div", { class: "field-error", role: "alert" });
/** A labelled row like the form's own. */
const row = (label, control, attrs = {}) => el("div", { class: "field", ...attrs }, el("span", { class: "field-label" }, label), control);
const titleOf = (r) => r.fields.title ?? r.id.slice(0, 8);

/** Today's tasks the member may time, by the start. */
async function todayTasks(bar) {
  const day = await get(`/workspaces/${bar.ws}/today`);
  return day.tasks.map((x) => ({ id: x.record.id, label: titleOf(x.record), hint: x.record.fields.start ?? "" }));
}

/** A table of sessions the member writes: values for a stopwatch without a task go there. */
function sessionTable(store) {
  return [...store.collections.values()].find((c) => !c.archived_at && store.fits(c.schema, SESSION) && store.canCollection("records.create", c.id)) ?? null;
}

/** What a person gives a session besides the time: a direction, a note. */
function ownFields(store, coll) {
  return store.fieldsOf(coll).filter((f) => f.write && !OWN.includes(f.id));
}

export async function startNow(bar, input) {
  try {
    bar.set(await post(bar.path, input));
    return true;
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return false;
  }
}

export async function startDialog(bar) {
  const { store, ctx } = bar.app;
  const coll = sessionTable(store);
  if (!coll) return toast(t("err_sw_no_table"), { kind: "error" });
  const tasks = await todayTasks(bar).catch(() => []);
  const free = ownFields(store, coll.id);
  const form = new RecordForm(free, null, ctx);
  const error = errorLine();
  const pick = new Select({ options: tasks, label: t("sw_task"), empty: t("sw_no_task"), onChange: () => (form.node.hidden = Boolean(pick.value)) });
  await openDialog({
    title: t("sw_start_title"),
    body: el("div", { class: "form" }, row(t("sw_task"), pick.node), el("p", { class: "text-muted" }, t("sw_start_hint")), form.node, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("sw_start"),
        primary: true,
        run: async () => {
          let input;
          if (pick.value) input = { task: pick.value };
          else {
            const values = form.collect();
            if (!values) return false;
            input = { collection: coll.id, fields: values.fields };
          }
          try {
            bar.set(await post(bar.path, input));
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

/** The running stopwatch: another task, a note, or thrown away. */
export async function panelDialog(bar) {
  const { store, ctx } = bar.app;
  const sw = bar.here;
  const tasks = await todayTasks(bar).catch(() => []);
  if (sw.task_id && !tasks.some((o) => o.id === sw.task_id)) tasks.unshift({ id: sw.task_id, label: t("sw_task") });
  const pick = new Select({ options: tasks, value: sw.task_id, label: t("sw_task"), empty: t("sw_no_task") });
  const note = store.fieldsOf(sw.collection_id).filter((f) => f.write && f.id === "note");
  const form = new RecordForm(note, null, ctx, { start: { note: sw.fields.note ?? null } });
  const error = errorLine();
  await openDialog({
    title: t("sw_panel"),
    body: el("div", { class: "form" }, row(t("sw_task"), pick.node), form.node, error),
    actions: [
      { label: t("sw_discard"), danger: true, run: () => discardAsked(bar) },
      { label: t("cancel") },
      {
        label: t("save"),
        primary: true,
        run: async () => {
          const values = form.collect();
          if (!values) return false;
          const fields = { ...sw.fields, ...values.fields };
          try {
            const body = pick.value ? { revision: sw.revision, task: pick.value, fields: { note: fields.note ?? null } } : { revision: sw.revision, collection: sw.collection_id, fields };
            bar.set(await patch(bar.path, body));
            return true;
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

async function discardAsked(bar) {
  const yes = await openDialog({
    title: t("sw_discard_title"),
    body: el("p", {}, t("sw_discard_text")),
    actions: [{ label: t("cancel") }, { label: t("sw_discard"), danger: true, run: () => true }],
  });
  if (yes !== true) return false;
  await bar.discard();
  return true;
}

/** Stop: the session with its time and note, and the task done if it is. */
export async function stopDialog(bar) {
  const { store, ctx } = bar.app;
  const sw = bar.here;
  const ran = bar.seconds();
  const fields = store.fieldsOf(sw.collection_id).filter((f) => f.write && (f.id === "duration" || f.id === "note"));
  const form = new RecordForm(fields, null, ctx, { start: { duration: Math.max(ran, 0), note: sw.fields.note ?? null } });
  const error = errorLine();
  const done = el("input", { type: "checkbox" });
  const fact = el("textarea", { class: "input textarea", rows: 2, "aria-label": t("sw_fact") });
  const factRow = row(t("sw_fact"), fact, { hidden: true });
  done.addEventListener("change", () => (factRow.hidden = !done.checked));
  const long = ran >= LONG_SECONDS ? el("p", { class: "message message-warning" }, t("sw_long", { time: formatDuration(ran - (ran % 60), durationUnits()) })) : null;
  const short = ran < 60 ? el("p", { class: "message" }, t("sw_short")) : null;
  const doneRow = sw.task_id ? el("label", { class: "check-row" }, done, t("sw_done")) : null;
  await openDialog({
    title: t("sw_stop_title", { name: bar.label() }),
    body: el("div", { class: "form" }, long, short, form.node, doneRow, factRow, error),
    actions: [
      { label: t("sw_discard"), danger: true, run: () => discardAsked(bar) },
      { label: t("cancel") },
      {
        label: t("sw_save"),
        primary: true,
        run: async () => {
          const values = form.collect();
          if (!values) return false;
          const { duration, ...rest } = values.fields;
          const body = { revision: sw.revision, fields: rest, done: done.checked };
          if (duration !== undefined && duration !== null && duration !== ran) body.duration = duration;
          if (done.checked && fact.value.trim()) body.fact = fact.value.trim();
          try {
            await post(`${bar.path}/stop`, body);
            bar.set(null);
            toast(t("sw_saved", { time: formatDuration((duration ?? ran) - ((duration ?? ran) % 60), durationUnits()) }));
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
