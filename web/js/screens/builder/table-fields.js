// The fields of a table, set up in place in the builder's settings (docs/085): each field
// a line — its name changed where it stands, its type, «required», a menu for the rest —
// moved by dragging; a line at the end adds one by name and type with Enter. A ready
// table's own fields are locked; the fields added to it change like an own table's.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { draggable, dropZone } from "../../ui/drag.js";
import { icon } from "../../ui/icon.js";
import { menuButton } from "../../ui/menu.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { change, idFromTitle, optionsFor, remove as removeExtra } from "../user-fields.js";
import { optionsDialog, remove as removeOwn, retypeDialog, send } from "../own-fields.js";

const CHOICES = new Set(["core.choice", "core.multi"]);
/** Types whose options are asked when the field is added. */
const ASKS = new Set(["core.decimal", "core.choice", "core.multi", "core.ref"]);

/** The fields that can change: an own table's, or those added to a ready one. */
const editable = (c) => (c.own ? c.own.fields : c.fields);

export function fieldsEditor(b, c) {
  const { store } = b;
  const locked = c.own ? [] : (store.schemaOf(c)?.fields ?? []);
  const list = el("ul", { class: "tf-list", "aria-label": t("records_fields") });
  const mark = el("li", { class: "tf-mark", hidden: true, "aria-hidden": "true" });
  const rows = editable(c).map((f, n) => row(b, c, f, n));
  fill(list, locked.map((f) => lockedRow(store, f)), rows, mark);
  if (!locked.length && !rows.length) list.append(el("li", { class: "tf-empty text-muted" }, t("own_table_empty")));
  if (rows.length > 1 && c.own) reorder(b, c, list, mark);
  return el("div", { class: "tf" }, list, removedLine(b, c), addLine(b, c));
}

function typeName(store, f) {
  const name = title(store.types.get(f.type)?.title) || f.type;
  if (f.type !== "core.ref") return name;
  const target = [...store.collections.values()].find((x) => x.schema === f.target);
  return `${name} → ${target?.name ?? (title(store.schemaById(f.target)?.title) || f.target)}`;
}

function lockedRow(store, f) {
  return el(
    "li",
    { class: "tf-row is-locked", title: t("tf_locked") },
    icon("lock", "tf-grip"),
    el("span", { class: "tf-name" }, title(f.title)),
    el("span", { class: "tf-type text-muted" }, typeName(store, f)),
    f.required ? el("span", { class: "tf-req text-muted" }, "*") : null,
  );
}

function row(b, c, f, n) {
  const { app, store } = b;
  const name = el("button", { type: "button", class: "tf-name tf-name-edit", title: t("rename"), onclick: () => rename(b, c, f, name) }, title(f.title));
  const required = el("input", {
    type: "checkbox",
    class: "checkbox",
    checked: f.required,
    title: t("field_required"),
    "aria-label": `${t("field_required")}: ${title(f.title)}`,
    onchange: (e) => change(app, c.id, f.id, { required: e.target.checked }).catch((err) => ((e.target.checked = f.required), toast(errorText(err), { kind: "error" }))),
  });
  return el(
    "li",
    { class: "tf-row", dataset: { n: String(n) } },
    icon(c.own ? "grip" : "edit", "tf-grip"),
    name,
    el("span", { class: "tf-type text-muted" }, typeName(store, f)),
    required,
    menuButton(t("actions"), () => fieldMenu(b, c, f), "btn btn-ghost btn-icon btn-small"),
  );
}

function fieldMenu(b, c, f) {
  const { app } = b;
  if (!c.own) return [{ label: t("field_remove"), icon: "trash", danger: true, run: () => removeExtra(app, c.id, f) }];
  const notebook = f.type === "core.long_text";
  return [
    CHOICES.has(f.type) ? { label: t("field_options"), icon: "list", run: () => optionsDialog(app, c.id, f) } : null,
    notebook ? { label: f.notebook ? t("field_notebook_off") : t("field_notebook"), icon: "book", run: () => change(app, c.id, f.id, { notebook: !f.notebook }).catch((e) => toast(errorText(e), { kind: "error" })) } : null,
    notebook ? { label: f.reading ? t("field_reading_off") : t("field_reading"), icon: "external", run: () => change(app, c.id, f.id, { reading: !f.reading }).catch((e) => toast(errorText(e), { kind: "error" })) } : null,
    { label: t("field_retype"), icon: "settings", run: () => retypeDialog(app, c.id, f) },
    "-",
    { label: t("field_remove"), icon: "trash", danger: true, run: () => removeOwn(app, c.id, f) },
  ].filter(Boolean);
}

/** The name becomes a field where it stands: Enter or leaving it saves, Esc keeps it. */
function rename(b, c, f, target) {
  const input = el("input", { class: "input tf-name-input", value: title(f.title), maxlength: "100", "aria-label": t("rename") });
  const release = b.holdDraw();
  let done = false;
  const finish = async (save) => {
    if (done) return;
    done = true;
    const typed = input.value.trim();
    if (save && typed && typed !== title(f.title)) await change(b.app, c.id, f.id, { title: typed }).catch((e) => toast(errorText(e), { kind: "error" }));
    release();
    b.draw();
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") finish(true);
    else if (e.key === "Escape") finish(false);
  });
  input.addEventListener("blur", () => finish(true));
  target.replaceWith(input);
  input.focus();
  input.select();
}

/** Lines of an own table are dragged to their new place; the server renumbers the rest. */
function reorder(b, c, list, mark) {
  for (const node of list.querySelectorAll(".tf-row[data-n]")) {
    const n = Number(node.dataset.n);
    draggable(node, { start: () => ({ type: "field", coll: c.id, n }), label: () => node.querySelector(".tf-name")?.textContent ?? "", onEnd: () => b.dragEnded() });
  }
  const place = (y) => {
    const rows = [...list.querySelectorAll(".tf-row[data-n]")];
    const at = rows.findIndex((r) => {
      const box = r.getBoundingClientRect();
      return y < box.top + box.height / 2;
    });
    return at < 0 ? rows.length : at;
  };
  dropZone(list, {
    over: (p, x, y) => {
      if (p.type !== "field" || p.coll !== c.id) return null;
      const at = place(y);
      const rows = [...list.querySelectorAll(".tf-row[data-n]")];
      const ref = rows[at] ?? null;
      list.insertBefore(mark, ref ?? rows.at(-1)?.nextSibling ?? null);
      mark.hidden = false;
      return { at };
    },
    leave: () => (mark.hidden = true),
    drop: (p, hint) => {
      mark.hidden = true;
      const to = hint.at > p.n ? hint.at - 1 : hint.at;
      if (to !== p.n) send(b.app, c.id, `${editable(c)[p.n].id}/move`, { position: to });
    },
  });
}

/** Fields taken away from an own table: their data stays, each can come back. */
function removedLine(b, c) {
  const removed = c.own?.removed ?? [];
  if (!removed.length) return null;
  return el(
    "p",
    { class: "tf-removed text-muted" },
    t("tf_removed"),
    " ",
    removed.map((f, i) => [i ? ", " : "", el("button", { type: "button", class: "btn btn-link", title: t("restore"), onclick: () => send(b.app, c.id, `${f.id}/restore`) }, title(f.title))]),
  );
}

/** The line that adds a field: its name, its type, and what the type asks (choices, a table to link to). */
function addLine(b, c) {
  const { app, store } = b;
  const types = store.catalog.field_types.map((ft) => ({ id: ft.id, label: title(ft.title) || ft.id }));
  const extra = el("div", { class: "tf-extra" });
  const error = el("p", { class: "field-error", role: "alert" });
  let options = optionsFor(app, "core.text");
  const type = new Select({
    options: types,
    value: "core.text",
    label: t("field_type"),
    allowClear: false,
    onChange: (v) => {
      options = optionsFor(app, v);
      fill(extra, ASKS.has(v) ? options.node : null);
    },
  });
  const name = el("input", { class: "input tf-new-name", maxlength: "100", placeholder: t("tf_new_name"), "aria-label": t("field_new") });
  const add = async () => {
    const text = name.value.trim();
    if (!text) return name.focus();
    const now = store.collections.get(c.id);
    const field = { type: type.value, title: text, required: false, ...options.get() };
    if (!now.own) field.id = idFromTitle(text);
    try {
      const next = await api.post(store.path(`/collections/${c.id}/fields`), { revision: now.revision, field });
      // The settings are drawn anew (more than once: the table, then the rights); the next field is typed right away.
      b.focusNewField = { id: c.id, until: Date.now() + 2000 };
      store.putCollection(next);
      await store.refreshRights();
    } catch (e) {
      error.textContent = errorText(e);
    }
  };
  name.addEventListener("keydown", (e) => e.key === "Enter" && (e.preventDefault(), add()));
  const node = el("div", { class: "tf-add" }, el("div", { class: "tf-add-row" }, name, type.node, el("button", { type: "button", class: "btn btn-small", onclick: add }, icon("plus"), t("tf_add"))), extra, error);
  if (b.focusNewField?.id === c.id && Date.now() < b.focusNewField.until) queueMicrotask(() => name.isConnected && name.focus());
  return node;
}
