// Collections of a section: create (an empty own table, or from a schema of the catalog
// with its starting data), rename, archive, and the "⋯" menu of a collection tab.

import * as api from "../core/api.js";
import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { nameDialog } from "./workspace-dialogs.js";

// The choice of an own table instead of a schema (docs/056).
const EMPTY = "own:empty";

const label = (text, control, error) => el("label", { class: "field" }, el("span", { class: "field-label" }, text), control, error);

/** Datasets of a schema as checkboxes, all off: starting data is a choice, not a default. */
function datasetBoxes(store, schemaId) {
  if (!schemaId || schemaId === EMPTY) return { node: el("div", {}), picked: () => [] };
  const sets = store.catalog.datasets.filter((d) => d.schema === schemaId);
  const boxes = sets.map((d) => ({ id: d.id, box: el("input", { type: "checkbox", class: "checkbox" }) }));
  const node = sets.length
    ? el(
        "fieldset",
        { class: "field" },
        el("legend", { class: "field-label" }, t("datasets")),
        sets.map((d, i) => el("label", { class: "check-row" }, boxes[i].box, el("span", {}, title(d.title)), el("span", { class: "text-muted" }, ` · ${t("records_n", { n: d.records })}`))),
      )
    : el("p", { class: "text-muted" }, t("datasets_none"));
  return { node, picked: () => boxes.filter((b) => b.box.checked).map((b) => b.id) };
}

/** `schema`: chosen beforehand (the builder's catalog); `onMade(c)`: instead of opening it. */
export async function createCollection(app, sectionId, { schema: preset = null, onMade = null } = {}) {
  const { store } = app;
  const schemas = [{ id: EMPTY, label: t("collection_empty"), hint: t("collection_empty_hint") }, ...store.catalog.schemas.map((s) => ({ id: s.id, label: title(s.title), hint: title(store.catalog.packages.find((p) => p.id === s.id.split(".")[0])?.title) }))];
  const placeholder = (id) => (id === EMPTY ? "" : (schemas.find((s) => s.id === id)?.label ?? ""));
  const name = el("input", { class: "input input-wide", maxlength: "100", "aria-label": t("name"), placeholder: t("collection_name_hint") });
  const error = el("div", { class: "field-error", role: "alert" });
  const sets = el("div", {});
  let datasets = datasetBoxes(store, preset);
  if (preset) name.placeholder = placeholder(preset);
  const schema = new Select({
    options: schemas,
    value: preset,
    label: t("schema"),
    allowClear: false,
    onChange: (id) => {
      datasets = datasetBoxes(store, id);
      sets.replaceChildren(datasets.node);
      name.placeholder = placeholder(id);
    },
  });
  sets.replaceChildren(datasets.node);
  await openDialog({
    title: t("collection_new"),
    body: el("div", { class: "form" }, label(t("schema"), schema.node), label(t("name"), name), sets, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("create"),
        primary: true,
        run: async () => {
          if (!schema.value) {
            error.textContent = t("v_required");
            schema.node.focus();
            return false;
          }
          if (schema.value === EMPTY && !name.value.trim()) {
            error.textContent = t("collection_empty_name");
            name.focus();
            return false;
          }
          try {
            const body = { section_id: sectionId };
            if (schema.value !== EMPTY) Object.assign(body, { schema: schema.value, datasets: datasets.picked() });
            if (name.value.trim()) body.name = name.value.trim();
            const c = await api.post(store.path("/collections"), body);
            store.putCollection(c);
            await store.refreshRights();
            if (onMade) return void onMade(c);
            if (c.own) (await import("./own-fields.js")).ownFieldsDialog(app, c.id);
            // A section with pages shows only them: the table goes onto the open one (docs/085).
            const page = await placeOnPage(store, sectionId, c);
            app.router.go(`/w/${store.ws.id}/s/${sectionId}${page ? `?page=${page.id}` : `?c=${c.id}`}`);
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

/** A new table as a block at the end of the section's open page (by the address) or first page; null without pages. */
async function placeOnPage(store, sectionId, c) {
  const pages = store.pagesIn(sectionId);
  if (!pages.length) return null;
  const asked = new URLSearchParams(location.search).get("page");
  const page = pages.find((p) => p.id === asked) ?? pages[0];
  const [{ tableView }, { insertBlock }] = await Promise.all([import("./builder/place.js"), import("./builder/ops.js")]);
  const view = tableView(store, c);
  return view ? insertBlock(store, page, page.blocks.length, { view: view.id, collection: c.id }) : null;
}

function rename(app, id) {
  const c = app.store.collections.get(id);
  return nameDialog(t("rename"), c.name, (name) => saveName(app, id, name));
}

/** A new name of a collection, saved; the error is said in a notice. */
export async function renameCollection(app, id, name) {
  try {
    await saveName(app, id, name);
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

async function saveName(app, id, name) {
  const { store } = app;
  const c = store.collections.get(id);
  store.putCollection(await api.patch(store.path(`/collections/${id}`), { revision: c.revision, name }));
}

async function archive(app, id) {
  const { store } = app;
  const c = store.collections.get(id);
  const ok = await confirmDialog(t("collection_archive"), t("collection_archive_text", { name: c.name }), { confirm: t("collection_archive"), danger: true });
  if (!ok) return;
  try {
    store.putCollection(await api.post(store.path(`/collections/${id}/archive`), {}));
    toast(t("collection_archived", { name: c.name }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

/** The "⋯" menu of a collection: only for those who configure it. */
export function collectionMenu(app, id) {
  return [
    app.store.collections.get(id)?.own
      ? { label: t("own_table_fields"), run: async () => (await import("./own-fields.js")).ownFieldsDialog(app, id) }
      : { label: t("own_fields"), run: async () => (await import("./user-fields.js")).userFieldsDialog(app, id) },
    { label: t("rename"), run: () => rename(app, id) },
    "-",
    { label: t("collection_archive"), danger: true, run: () => archive(app, id) },
  ];
}
