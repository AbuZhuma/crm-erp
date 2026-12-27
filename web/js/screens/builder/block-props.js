// Settings of a block: which collection, which view, which form shows its records, and
// the block's own columns, sort and filters over the view's. A setting the block does
// not set comes from the view; "as in the view" drops the block's own.

import { el, debounce } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { Select } from "../../ui/select.js";
import { META } from "../table-state.js";
import { openColumns } from "../columns.js";
import { askFilter, rawChips, rawFilter } from "../filters.js";
import { actionList, prop, propsTitle, wikiLink } from "./props.js";
import { setBlock } from "./ops.js";
import { removeBlock } from "./place.js";
import { viewIcon } from "./names.js";
import { icon } from "../../ui/icon.js";

const DIRS = [
  { id: "asc", label: "sort_asc" },
  { id: "desc", label: "sort_desc" },
];

/** A block with `patch` applied; a key set to undefined is dropped (back to the view). */
function patched(block, patch) {
  const next = { ...block, ...patch };
  for (const k of Object.keys(next)) if (next[k] === undefined || next[k] === null) delete next[k];
  return next;
}

const isForm = (view) => view?.view_kind === "core.form";

/** Does every field a block's settings name exist in `fields`? */
function settingsFit(block, ids) {
  const named = [...(block.columns ?? []), block.sort?.field, ...(block.filters ?? []).map((f) => f.field)].filter(Boolean);
  return named.every((id) => ids.has(id) || id.startsWith("@") || id === "created_at" || id === "updated_at");
}

const KEPT_FORM = "@block";

export function blockProps(b, page, n) {
  const { store, app } = b;
  const block = page.blocks[n];
  const view = store.views.get(block.view);
  const coll = store.collections.get(block.collection);
  const fields = coll ? store.fieldsOf(coll.id) : [];
  // Always the page as the store has it now: an earlier save changed its revision.
  // `null` removes the block.
  const save = (patch) => {
    const now = store.pages.get(page.id);
    return now ? setBlock(store, now, n, patch && patched(now.blocks[n], patch)) : Promise.resolve(null);
  };
  const field = (label, control, extra = null) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), control, extra);
  const own = (key) => (block[key] !== undefined ? el("button", { type: "button", class: "btn btn-link", onclick: () => save({ [key]: undefined }) }, t("as_in_view")) : el("span", { class: "text-muted props-note" }, t("from_view")));

  const collections = store.collectionsIn(b.id).filter((c) => view && store.fits(c.schema, view.requires));
  const collSelect = new Select({
    options: collections.map((c) => ({ id: c.id, label: c.name })),
    value: block.collection,
    label: t("collection"),
    allowClear: false,
    onChange: (id) => {
      const next = store.collections.get(id);
      const ids = new Set(store.fieldsOf(id).map((f) => f.id));
      const form = block.form && (store.packageForms.has(block.form) ? store.fits(next.schema, store.packageForms.get(block.form).requires) : false);
      const groups = block.groups?.every((g) => g.fields.every((f) => ids.has(f)));
      const keep = settingsFit(block, ids);
      save({ collection: id, form: form ? block.form : undefined, groups: groups ? block.groups : undefined, columns: keep ? block.columns : undefined, sort: keep ? block.sort : undefined, filters: keep ? block.filters : undefined });
    },
  });
  const views = [...store.views.values()].filter((v) => coll && store.fits(coll.schema, v.requires));
  const viewSelect = new Select({ options: views.map((v) => ({ id: v.id, label: title(v.title), hint: v.id })), value: block.view, label: t("kind_view"), allowClear: false, onChange: (id) => save(isForm(store.views.get(id)) ? { view: id, columns: undefined, sort: undefined, filters: undefined } : { view: id }) });
  const packageForms = [...store.packageForms.values()].filter((f) => coll && store.fits(coll.schema, f.requires));
  // The form a block keeps (docs/070) stays chosen until another is picked.
  const kept = block.groups ? [{ id: KEPT_FORM, label: t("form_block") }] : [];
  const formOptions = [...kept, ...packageForms.map((f) => ({ id: f.id, label: title(f.title), hint: f.id })), ...(coll ? store.formsOf(coll.id) : []).map((f) => ({ id: f.id, label: f.name, hint: t("form_own_short") }))];
  const formSelect = new Select({ options: formOptions, value: block.groups ? KEPT_FORM : (block.form ?? null), label: t("kind_form"), empty: t("form_all_fields"), onChange: (id) => id !== KEPT_FORM && save({ form: id ?? undefined, groups: undefined }) });

  return el(
    "div",
    { class: "props" },
    propsTitle(viewIcon(view), view ? title(view.title) : t("kind_view"), coll?.name ?? block.collection),
    view ? prop(t("view_kind"), wikiLink(view.view_kind, t(`kind_${view.view_kind.replace("core.", "")}`))) : null,
    field(t("collection"), collSelect.node),
    field(t("kind_view"), viewSelect.node),
    field(t("kind_form"), formSelect.node),
    // A form shows no records, so it has nothing to sort or filter (docs/056).
    ...(view && coll && !isForm(view)
      ? [el("h4", { class: "props-sub" }, t("block_own")), columnsSetting(block, view, fields, save, own), sortSetting(block, view, fields, save, own), filtersSetting(block, view, fields, save, own, app.ctx)]
      : []),
    actionList([{ label: t("block_remove"), danger: true, run: () => removeBlock(b, page, n) }]),
  );
}

const labelOf = (fields) => (id) => {
  const meta = META.find((m) => m.id === id);
  return meta ? t(meta.label) : title(fields.find((f) => f.id === id)?.title) || id;
};

function columnsSetting(block, view, fields, save, own) {
  const shown = block.columns ?? view.columns;
  const all = [...fields.map((f) => f.id), ...META.map((m) => m.id)];
  const state = [...shown.filter((id) => all.includes(id)), ...all.filter((id) => !shown.includes(id))].map((id) => ({ id, hidden: !shown.includes(id) }));
  // The list changes with every click; the block is saved once the clicks stop.
  const saveSoon = debounce((list) => save({ columns: list.filter((c) => !c.hidden).map((c) => c.id) }), 700);
  const names = shown.map(labelOf(fields)).join(", ");
  return el(
    "div",
    { class: "field" },
    el("span", { class: "field-label" }, t("columns")),
    el("p", { class: "props-value" }, names),
    el("div", { class: "props-inline" }, el("button", { type: "button", class: "btn btn-small", onclick: (e) => openColumns(e.currentTarget, state, labelOf(fields), saveSoon) }, t("columns_choose")), own("columns")),
  );
}

function sortSetting(block, view, fields, save, own) {
  const current = block.sort ?? view.sort ?? null;
  const options = [...fields.filter((f) => f.ops.length).map((f) => ({ id: f.id, label: title(f.title) })), ...META.filter((m) => m.sort).map((m) => ({ id: m.sort, label: t(m.label) }))];
  const by = new Select({ options, value: current?.field ?? null, label: t("sort_by"), empty: t("sort_none"), allowClear: false, onChange: (id) => save({ sort: { field: id, dir: current?.dir ?? "asc" } }) });
  const dir = new Select({ options: DIRS.map((d) => ({ id: d.id, label: t(d.label) })), value: current?.dir ?? "asc", label: t("sort_dir"), allowClear: false, disabled: !current, onChange: (d) => save({ sort: { field: current.field, dir: d } }) });
  return el("div", { class: "field" }, el("span", { class: "field-label" }, t("sort_by")), el("div", { class: "props-inline" }, by.node, dir.node), own("sort"));
}

function filtersSetting(block, view, fields, save, own, ctx) {
  const current = block.filters ?? view.filters;
  const add = async () => {
    const f = await askFilter(fields, ctx);
    if (f) save({ filters: [...current, rawFilter(f)] });
  };
  return el(
    "div",
    { class: "field" },
    el("span", { class: "field-label" }, t("filters")),
    el("div", { class: "cv-chips" }, rawChips(current, fields, ctx, (filters) => save({ filters })), current.length ? null : el("span", { class: "text-muted" }, t("filters_none"))),
    el("div", { class: "props-inline" }, el("button", { type: "button", class: "btn btn-small", onclick: add }, icon("filter"), t("filter")), own("filters")),
  );
}
