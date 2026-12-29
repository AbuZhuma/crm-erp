// A notebook block in the builder (docs/091): «Notebook» of «Add» asks for its table —
// this section's first, then those of other sections with their section — among tables
// with a long text and a choice field; the text and the parts are chosen at once and
// changed in the block's settings.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { targetChoices } from "../../core/rules.js";
import { openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { notebookSettings } from "../notebook-view/settings.js";

export const NOTEBOOK_VIEW = "core.any_notebook";

/** Tables a notebook can show: a long text and a choice field among their fields. */
function fitting(store, sectionId) {
  const all = targetChoices([...store.collections.values()], sectionId, "*", () => true);
  return all.filter((c) => store.canCollection("records.read", c.id) && notebookSettings(store, { collection: c.id }, {}));
}

/** Asks for the table and puts the block at place `at` of `page`. */
export async function addNotebook(b, page, at, put) {
  const { store } = b;
  const tables = fitting(store, b.id);
  if (!tables.length) return toast(t("nb_no_tables"), { kind: "error" }), null;
  const where = (c) => (c.section_id === b.id ? t("target_this_section") : (store.sections.get(c.section_id)?.name ?? t("section_hidden")));
  const select = new Select({ options: tables.map((c) => ({ id: c.id, label: c.name, hint: where(c) })), value: tables.length === 1 ? tables[0].id : null, label: t("nb_pick_table"), allowClear: false, empty: t("choose") });
  const error = el("p", { class: "field-error", role: "alert" });
  const id = await openDialog({
    title: t("pal_notebook"),
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("nb_pick_hint")), el("label", { class: "field" }, el("span", { class: "field-label" }, t("nb_pick_table")), select.node), error),
    actions: [{ label: t("cancel") }, { label: t("nb_add"), primary: true, run: () => select.value || ((error.textContent = t("rule_targets_needed")), false) }],
  });
  if (!id) return null;
  const s = notebookSettings(store, { collection: id }, {});
  return put(b, page, at, { view: NOTEBOOK_VIEW, collection: id, text: s.text.id, group_by: s.by.id });
}

/** Settings of a notebook block: which long text it shows and which choice parts it. */
export function notebookFields(store, block, save) {
  const fields = store.fieldsOf(block.collection);
  const s = notebookSettings(store, block, {});
  if (!s) return [el("p", { class: "message message-warning" }, t("nb_needs"))];
  const pick = (label, type, value, key) => {
    const select = new Select({ options: fields.filter((f) => f.type === type).map((f) => ({ id: f.id, label: title(f.title) })), value, label, allowClear: false, onChange: (v) => save({ [key]: v }) });
    return el("div", { class: "field" }, el("span", { class: "field-label" }, label), select.node);
  };
  return [pick(t("nb_text"), "core.long_text", s.text.id, "text"), pick(t("nb_group_by"), "core.choice", s.by.id, "group_by")];
}
