// An own form of a collection: its groups, each with a title, 1 to 3 columns and fields in
// order. Edits are a draft until "Save", so a half-made layout is never shown to others;
// the draft is kept on the builder and outlives redraws caused by other changes.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { confirmDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { actionList, prop } from "./props.js";
import { archiveForm, saveForm } from "./ops.js";

const COLUMNS = [1, 2, 3].map((n) => ({ id: n, label: String(n) }));

/** The draft of `form`: the kept one if it is of this very version, else a fresh copy. */
function draftOf(b, form) {
  const d = b.formDraft;
  if (d && d.id === form.id && d.revision === form.revision) return d;
  b.formDraft = { id: form.id, revision: form.revision, name: form.name, groups: form.groups.map((g) => ({ title: title(g.title), columns: g.columns, fields: [...g.fields] })), dirty: false };
  return b.formDraft;
}

const iconButton = (label, text, run, disabled = false) => el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": label, title: label, disabled, onclick: run }, text);

function swap(list, i, by) {
  const j = i + by;
  if (j < 0 || j >= list.length) return;
  [list[i], list[j]] = [list[j], list[i]];
}

export function formProps(b, form) {
  const { store } = b;
  const coll = store.collections.get(form.collection_id);
  const fields = store.fieldsOf(form.collection_id);
  const draft = draftOf(b, form);
  const node = el("div", { class: "props form-editor" });
  const error = el("div", { class: "field-error", role: "alert" });
  const label = (id) => title(fields.find((f) => f.id === id)?.title) || id;

  const changed = () => {
    draft.dirty = true;
    draw();
  };

  const fieldRow = (g, id, i) =>
    el(
      "li",
      { class: "fe-field" },
      el("span", { class: "fe-field-name" }, label(id)),
      iconButton(t("move_up"), "↑", () => (swap(g.fields, i, -1), changed()), i === 0),
      iconButton(t("move_down"), "↓", () => (swap(g.fields, i, 1), changed()), i === g.fields.length - 1),
      iconButton(t("form_field_remove"), "×", () => (g.fields.splice(i, 1), changed())),
    );

  const groupBox = (g, gi) => {
    const used = new Set(draft.groups.flatMap((x) => x.fields));
    const free = fields.filter((f) => !used.has(f.id));
    const name = el("input", { class: "input", value: g.title, maxlength: "100", "aria-label": t("form_group_title"), oninput: () => ((g.title = name.value), (draft.dirty = true), (save.disabled = false)) });
    const cols = new Select({ options: COLUMNS, value: g.columns, label: t("form_columns"), allowClear: false, onChange: (v) => ((g.columns = v), changed()) });
    const add = free.length ? new Select({ options: free.map((f) => ({ id: f.id, label: title(f.title) })), label: t("form_field_add"), empty: `+ ${t("form_field_add")}`, onChange: (id) => id && (g.fields.push(id), changed()) }).node : null;
    return el(
      "section",
      { class: "fe-group" },
      el(
        "div",
        { class: "fe-group-head" },
        name,
        el("span", { class: "fe-cols" }, el("span", { class: "text-muted" }, t("form_columns")), cols.node),
        iconButton(t("move_up"), "↑", () => (swap(draft.groups, gi, -1), changed()), gi === 0),
        iconButton(t("move_down"), "↓", () => (swap(draft.groups, gi, 1), changed()), gi === draft.groups.length - 1),
        iconButton(t("form_group_remove"), "×", () => (draft.groups.splice(gi, 1), changed()), draft.groups.length === 1),
      ),
      g.fields.length ? el("ol", { class: "fe-fields" }, g.fields.map((id, i) => fieldRow(g, id, i))) : el("p", { class: "text-muted" }, t("form_group_empty")),
      add,
    );
  };

  const save = el("button", { type: "button", class: "btn btn-primary", onclick: () => submit() }, t("save"));
  const submit = async () => {
    save.disabled = true;
    error.textContent = "";
    try {
      await saveForm(store, form, { name: draft.name.trim(), groups: draft.groups.map((g) => ({ ...g, title: g.title.trim() })) });
      b.formDraft = null;
    } catch (e) {
      save.disabled = false;
      error.textContent = errorText(e);
    }
  };
  const revert = () => {
    b.formDraft = null;
    b.draw();
  };
  const archive = async () => {
    if (await confirmDialog(t("form_archive"), t("form_archive_text", { name: form.name }), { confirm: t("form_archive"), danger: true })) archiveForm(store, form);
  };

  const draw = () => {
    save.disabled = !draft.dirty;
    const used = new Set(draft.groups.flatMap((x) => x.fields));
    const rest = fields.filter((f) => !used.has(f.id)).length;
    const name = el("input", { class: "input input-wide", value: draft.name, maxlength: "100", "aria-label": t("name"), oninput: () => ((draft.name = name.value), (draft.dirty = true), (save.disabled = false)) });
    fill(
      node,
      el("h3", { class: "props-title" }, form.name),
      prop(t("collection"), coll?.name ?? ""),
      el("label", { class: "field" }, el("span", { class: "field-label" }, t("name")), name),
      draft.groups.map(groupBox),
      el("button", { type: "button", class: "btn btn-small", onclick: () => (draft.groups.push({ title: t("form_group_new"), columns: 1, fields: [] }), changed()) }, `+ ${t("form_group")}`),
      rest ? el("p", { class: "text-muted props-note" }, t("form_rest", { n: rest })) : null,
      el("div", { class: "props-inline fe-save" }, save, el("button", { type: "button", class: "btn", disabled: !draft.dirty, onclick: revert }, t("cancel"))),
      error,
      actionList([{ label: t("form_archive"), danger: true, run: archive }]),
    );
  };
  draw();
  return node;
}
