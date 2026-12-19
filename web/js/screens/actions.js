// Actions (docs/023): buttons in a record's panel, in a table's head and over selected
// rows. An action with fields or a confirmation opens a dialog first; the server runs its
// steps in one command and the changes come back like any other, in real time.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { actionBlocker } from "../core/actions.js";
import { openDialog } from "../ui/dialog.js";
import { RecordForm } from "../ui/form.js";
import { menuButton } from "../ui/menu.js";
import { toast } from "../ui/toast.js";

/** The dialog's fields, shaped as the form takes a collection's. */
const inputFields = (def) => (def.input ?? []).map((f) => ({ ...f, source: "fields", write: true }));

/**
 * Ask for the dialog's fields and confirmation, then `send(input)` inside the dialog, so a
 * refusal shows under its field. Resolves to what `send` returned, or null.
 */
async function ask(app, def, n, send) {
  const fields = inputFields(def);
  if (!fields.length && !def.confirm && n === 1) return send({});
  const form = fields.length ? new RecordForm(fields, null, app.ctx) : null;
  const error = el("div", { class: "field-error", role: "alert" });
  const heading = n > 1 ? t("action_title_n", { action: title(def.title), n }) : title(def.title);
  const answer = await openDialog({
    title: heading,
    body: el("div", { class: "form" }, def.confirm ? el("p", {}, title(def.confirm)) : null, form?.node, error),
    onOpen: () => form?.focus(),
    actions: [
      { label: t("cancel") },
      {
        label: title(def.title),
        primary: true,
        run: async () => {
          const values = form ? form.collect() : { fields: {} };
          if (!values) return false;
          try {
            return { done: await send(values.fields) };
          } catch (e) {
            const field = e.field?.replace(/^input\./, "fields.");
            if (!(form && field && form.showServerError({ ...e, field }))) error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
  return answer && typeof answer === "object" ? answer.done : null;
}

/** The record again, announced like a saved one, since its steps may have changed it. */
async function refresh(app, id) {
  const fresh = await api.get(app.store.path(`/records/${id}`)).catch(() => null);
  if (fresh) {
    app.copies?.note(fresh);
    app.store.emit("record", fresh);
  }
  return fresh;
}

const runOn = (app, record, def, input) => api.command("POST", app.store.path(`/records/${record.id}/actions/${def.id}`), { input, revision: record.revision });

/** Run an action on one record; resolves to the record as it is now, or null. */
export async function runOnRecord(app, record, def) {
  const ran = await ask(app, def, 1, (input) => runOn(app, record, def, input));
  if (!ran) return null;
  toast(t("action_done", { action: title(def.title) }), { kind: "success" });
  return refresh(app, record.id);
}

/** Run an action over a table. */
export async function runOnCollection(app, collId, def) {
  const ran = await ask(app, def, 1, (input) => api.command("POST", app.store.path(`/collections/${collId}/actions/${def.id}`), { input }));
  if (ran) toast(t("action_done", { action: title(def.title) }), { kind: "success" });
}

/** Run an action on many records, one by one, with one dialog. */
async function runOnMany(app, collId, records, def) {
  const { store } = app;
  const fields = store.fieldsOf(collId);
  const fits = (r) => !actionBlocker({ record: r, def, can: true, fields, online: true, lockedByOther: Boolean(store.lockedByOther("record", r.id)), me: store.mine.member_id });
  const ready = records.filter(fits);
  if (!ready.length) return toast(t("actions_none_fit_rows"), { kind: "error" });
  let done = 0;
  let firstError = null;
  // The first one runs inside the dialog, so a bad field shows there; then the rest.
  const answer = await ask(app, def, ready.length, async (input) => {
    await runOn(app, ready[0], def, input);
    return { input };
  });
  if (!answer) return;
  done = 1;
  for (const r of ready.slice(1)) {
    try {
      await runOn(app, r, def, answer.input);
      done += 1;
    } catch (e) {
      firstError ??= e;
    }
  }
  for (const r of ready) refresh(app, r.id);
  const skipped = records.length - done;
  if (!skipped) return toast(t("actions_done_n", { n: done }), { kind: "success" });
  const why = firstError ? errorText(firstError) : t("action_where");
  toast(`${t("steps_partly", { done, skipped })} ${why}`, { kind: done ? "info" : "error", ms: 8000 });
}

function reasonText(blocker, fields) {
  if (blocker.key !== "action_needs") return t(blocker.key);
  const f = fields.find((x) => x.id === blocker.field);
  return t("action_needs", { field: f ? title(f.title) : blocker.field });
}

/** Buttons of the record actions for the panel's record; null if it has none. */
export function recordActions(app, panel) {
  const { store } = app;
  const r = panel.record;
  if (!r) return null;
  const defs = store.actionsOf(panel.collId).filter((d) => d.on === "record");
  if (!defs.length) return null;
  const fields = store.fieldsOf(panel.collId);
  const buttons = defs.map((def) => {
    const blocker = actionBlocker({
      record: r,
      def,
      can: store.canAction(panel.collId, def.id),
      fields,
      online: app.live?.state !== "offline",
      lockedByOther: Boolean(store.lockedByOther("record", r.id)),
      me: store.mine.member_id,
    });
    const button = el("button", { type: "button", class: "btn", disabled: Boolean(blocker), title: blocker ? reasonText(blocker, fields) : null }, title(def.title));
    button.addEventListener("click", async () => {
      if (panel.dirty) return toast(t("step_save_first"), { kind: "error" });
      button.disabled = true;
      try {
        const fresh = await runOnRecord(app, panel.record, def);
        if (fresh) {
          panel.record = fresh;
          panel.draw();
        }
      } catch (e) {
        toast(errorText(e), { kind: "error", ms: 8000 });
      } finally {
        button.disabled = false;
      }
    });
    return button;
  });
  return el("div", { class: "record-actions", role: "group", "aria-label": t("actions_of_record") }, buttons);
}

/** Buttons of the table actions the person may run, for a table's head. */
export function tableActions(app, collId) {
  const { store } = app;
  return store
    .actionsOf(collId)
    .filter((d) => d.on === "collection" && store.canAction(collId, d.id))
    .map((def) =>
      el("button", {
        type: "button",
        class: "btn",
        onclick: () => runOnCollection(app, collId, def).catch((e) => toast(errorText(e), { kind: "error", ms: 8000 })),
      }, title(def.title)),
    );
}

/** A menu of the record actions for selected rows; null if there are none. */
export function actionsMenu(app, collId, rows) {
  const { store } = app;
  const items = store
    .actionsOf(collId)
    .filter((d) => d.on === "record" && store.canAction(collId, d.id))
    .map((def) => ({ label: title(def.title), run: () => runOnMany(app, collId, rows(), def).catch((e) => toast(errorText(e), { kind: "error", ms: 8000 })) }));
  return items.length ? menuButton(t("actions"), () => items, "btn", t("actions")) : null;
}
