// Fields of an own table (docs/056): its whole structure, made here. A field keeps its
// type; its title, "required", place and choice options change. A removed field keeps
// its data and can come back.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { toast } from "../ui/toast.js";
import { icon } from "../ui/icon.js";
import { nameDialog } from "./workspace-dialogs.js";
import { Select } from "../ui/select.js";
import { addField, change, optionsFor } from "./user-fields.js";

const CHOICES = new Set(["core.choice", "core.multi"]);

/** A change of the table's structure, saved; the error is said in a notice. */
export async function send(app, collId, path, body = {}, method = "post") {
  const { store } = app;
  const c = store.collections.get(collId);
  try {
    const url = store.path(`/collections/${collId}/fields/${path}`);
    const payload = { revision: c.revision, ...body };
    store.putCollection(await (method === "delete" ? api.del(url, payload) : api.post(url, payload)));
    return true;
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return false;
  }
}

export async function remove(app, collId, f) {
  const ok = await confirmDialog(t("field_remove"), t("own_field_remove_text", { name: title(f.title) }), { confirm: t("field_remove"), danger: true });
  if (ok) await send(app, collId, f.id, {}, "delete");
}

/** The options of a choice field: titles change, new ones are added, unused ones go. */
export function optionsDialog(app, collId, f) {
  const rows = [];
  const list = el("div", { class: "edit-rows" });
  const error = el("div", { class: "field-error", role: "alert" });
  const addRow = (o = {}) => {
    const input = el("input", { class: "input input-wide", maxlength: "100", value: title(o.title) ?? "", "aria-label": t("field_option") });
    const row = { o, input, node: null };
    row.node = el(
      "div",
      { class: "edit-row" },
      input,
      el("button", { type: "button", class: "btn btn-ghost btn-icon", title: t("delete"), "aria-label": t("delete"), onclick: () => (rows.splice(rows.indexOf(row), 1), row.node.remove()) }, icon("close")),
    );
    rows.push(row);
    list.append(row.node);
    return input;
  };
  for (const o of f.options ?? []) addRow(o);
  const more = el("button", { type: "button", class: "btn btn-ghost", onclick: () => addRow().focus() }, icon("plus"), t("field_option_new"));
  return openDialog({
    title: t("field_options_of", { name: title(f.title) }),
    body: el("div", { class: "form" }, list, el("div", {}, more), error),
    actions: [
      { label: t("cancel") },
      {
        label: t("save"),
        primary: true,
        run: async () => {
          const options = rows
            .map(({ o, input }) => ({ o, text: input.value.trim() }))
            .filter((r) => r.text)
            .map(({ o, text }) => (o.id ? { id: o.id, title: text, closed: Boolean(o.closed) } : { title: text }));
          try {
            await change(app, collId, f.id, { options });
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

/** A new type: every value is converted on the server, or none is and it says why. */
export function retypeDialog(app, collId, f) {
  const { store } = app;
  const types = store.catalog.field_types.map((ft) => ({ id: ft.id, label: title(ft.title) || ft.id, hint: ft.id }));
  const extra = el("div", {});
  const error = el("div", { class: "field-error", role: "alert" });
  let options = optionsFor(app, f.type);
  const type = new Select({ options: types, value: f.type, label: t("field_type"), allowClear: false, onChange: (v) => ((options = optionsFor(app, v)), fill(extra, options.node)) });
  fill(extra, options.node);
  return openDialog({
    title: t("field_retype_of", { name: title(f.title) }),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("field_retype_text")), el("label", { class: "field" }, el("span", { class: "field-label" }, t("field_type")), type.node), extra, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("field_retype"),
        primary: true,
        run: async () => {
          const c = store.collections.get(collId);
          try {
            store.putCollection(await api.post(store.path(`/collections/${collId}/fields/${f.id}/type`), { revision: c.revision, field: { type: type.value, ...options.get() } }));
            // Values in the tables are of the new type now: read them again.
            store.emit("reload", collId);
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

function actionsOf(app, collId, f, n, count) {
  const ghost = (label, iconName, run, extra = {}) =>
    el("button", { type: "button", class: "btn btn-ghost btn-icon", title: label, "aria-label": label, onclick: run, ...extra }, icon(iconName));
  return el(
    "td",
    { class: "table-actions" },
    ghost(t("move_up"), "arrow-up", () => send(app, collId, `${f.id}/move`, { position: n - 1 }), { disabled: n === 0 }),
    ghost(t("move_down"), "arrow-down", () => send(app, collId, `${f.id}/move`, { position: n + 1 }), { disabled: n === count - 1 }),
    CHOICES.has(f.type) ? ghost(t("field_options"), "list", () => optionsDialog(app, collId, f)) : null,
    f.type === "core.long_text" ? notebookButton(app, collId, f) : null,
    ghost(t("rename"), "edit", () => nameDialog(t("rename"), title(f.title), (name) => change(app, collId, f.id, { title: name }))),
    ghost(t("field_retype"), "settings", () => retypeDialog(app, collId, f)),
    ghost(t("field_remove"), "trash", () => remove(app, collId, f), { class: "btn btn-ghost btn-icon btn-danger" }),
  );
}

/** A long text becomes the notebook of the record's page (docs/081); pressed, it is one. */
function notebookButton(app, collId, f) {
  const on = Boolean(f.notebook);
  const label = on ? t("field_notebook_off") : t("field_notebook");
  const run = () => change(app, collId, f.id, { notebook: !on }).catch((e) => toast(errorText(e), { kind: "error" }));
  return el("button", { type: "button", class: `btn btn-ghost btn-icon${on ? " is-on" : ""}`, title: label, "aria-label": label, "aria-pressed": String(on), onclick: run }, icon("book"));
}

function requiredBox(app, collId, f) {
  return el("input", {
    type: "checkbox",
    class: "checkbox",
    checked: f.required,
    "aria-label": t("field_required"),
    onchange: async (e) => {
      try {
        await change(app, collId, f.id, { required: e.target.checked });
      } catch (err) {
        e.target.checked = f.required;
        toast(errorText(err), { kind: "error" });
      }
    },
  });
}

function typeLabel(store, f) {
  const name = title(store.types.get(f.type)?.title) || f.type;
  if (f.type !== "core.ref") return name;
  const target = store.schemaById(f.target);
  return `${name} → ${title(target?.title) || f.target}`;
}

function liveRows(app, collId) {
  const { store } = app;
  const fields = store.collections.get(collId)?.own?.fields ?? [];
  if (!fields.length) return el("p", { class: "text-muted" }, t("own_table_empty"));
  return el(
    "table",
    { class: "table" },
    el("thead", {}, el("tr", {}, el("th", {}, t("name")), el("th", {}, t("field_type")), el("th", {}, t("field_required")), el("th", {}))),
    el(
      "tbody",
      {},
      fields.map((f, n) =>
        el("tr", {}, el("td", {}, title(f.title)), el("td", {}, typeLabel(store, f)), el("td", {}, requiredBox(app, collId, f)), actionsOf(app, collId, f, n, fields.length)),
      ),
    ),
  );
}

function removedRows(app, collId) {
  const { store } = app;
  const removed = store.collections.get(collId)?.own?.removed ?? [];
  if (!removed.length) return null;
  return el(
    "section",
    { class: "form" },
    el("h3", { class: "dialog-subtitle" }, t("own_fields_removed")),
    el("p", { class: "text-muted" }, t("own_fields_removed_text")),
    el(
      "table",
      { class: "table" },
      el(
        "tbody",
        {},
        removed.map((f) =>
          el(
            "tr",
            {},
            el("td", {}, title(f.title)),
            el("td", {}, typeLabel(store, f)),
            el("td", { class: "table-actions" }, el("button", { type: "button", class: "btn btn-ghost", onclick: () => send(app, collId, `${f.id}/restore`) }, icon("undo"), t("restore"))),
          ),
        ),
      ),
    ),
  );
}

/** The structure of an own table; redrawn after every change. */
export async function ownFieldsDialog(app, collId) {
  const { store } = app;
  const draw = () => [liveRows(app, collId), removedRows(app, collId)];
  const list = el("div", { class: "form" }, draw());
  const off = store.on("collections", (c) => {
    if (c?.id === collId) fill(list, draw());
  });
  const c = store.collections.get(collId);
  await openDialog({
    title: t("own_table_fields_of", { name: c.name }),
    wide: true,
    body: el(
      "div",
      { class: "form" },
      el("p", { class: "text-muted" }, t("own_table_fields_text")),
      list,
      el("div", {}, el("button", { type: "button", class: "btn", onclick: () => addField(app, collId) }, icon("plus"), t("field_new"))),
    ),
    actions: [{ label: t("close"), primary: true }],
  });
  off();
}
