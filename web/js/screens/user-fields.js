// Own fields of a collection: extra fields on top of the schema (docs/003). The type and
// its options are fixed once made; the title and "required" can change; a field with
// data cannot be removed (the server says so).

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { confirmDialog, openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { toast } from "../ui/toast.js";
import { nameDialog } from "./workspace-dialogs.js";
import { icon } from "../ui/icon.js";

const LATIN = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "e", ж: "zh", з: "z", и: "i", й: "y", к: "k",
  л: "l", м: "m", н: "n", о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f", х: "h", ц: "ts",
  ч: "ch", ш: "sh", щ: "sch", ъ: "", ы: "y", ь: "", э: "e", ю: "yu", я: "ya",
  ң: "n", ө: "o", ү: "u",
};

/**
 * A field ID from a title: Latin letters, digits and `_`, starting with a letter, at most
 * 40 characters, as the server wants it. "Дата оплаты" → "data_oplaty".
 */
export function idFromTitle(text) {
  const latin = [...text.toLowerCase()].map((ch) => LATIN[ch] ?? ch).join("");
  let id = latin.replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "");
  if (!/^[a-z]/.test(id)) id = `f_${id}`.replace(/_+$/, "");
  return id.slice(0, 40).replace(/_+$/, "");
}

const label = (text, control) => el("label", { class: "field" }, el("span", { class: "field-label" }, text), control);

/** Type options a user sets when adding a field; others keep the type's defaults. */
export function optionsFor(app, typeId) {
  const { store } = app;
  if (typeId === "core.decimal") {
    const scale = el("input", { class: "input input-number", type: "number", min: "0", max: "9", value: "2", "aria-label": t("field_scale") });
    return { node: label(t("field_scale"), scale), get: () => ({ scale: Number(scale.value) }) };
  }
  if (typeId === "core.choice" || typeId === "core.multi") {
    const list = el("textarea", { class: "input input-wide", rows: "5", placeholder: t("field_options_hint"), "aria-label": t("field_options") });
    const get = () => {
      const titles = list.value.split("\n").map((s) => s.trim()).filter(Boolean);
      const seen = new Set();
      return {
        options: titles.map((text, i) => {
          let id = idFromTitle(text) || `o${i + 1}`;
          while (seen.has(id)) id = `${id}_${i + 1}`;
          seen.add(id);
          return { id, title: text };
        }),
      };
    };
    return { node: label(t("field_options"), list), get };
  }
  if (typeId === "core.ref") {
    // The tables of the workspace by name (one per schema: a link goes to a schema's records),
    // then the interfaces, which any table playing them fits.
    const seen = new Set();
    const tables = [...store.collections.values()].filter((c) => !seen.has(c.schema) && seen.add(c.schema));
    const targets = [
      ...tables.map((c) => ({ id: c.schema, label: c.name, hint: store.sections.get(c.section_id)?.name ?? "" })),
      ...store.catalog.interfaces.map((i) => ({ id: i.id, label: title(i.title), hint: t("ref_any_with_role") })),
    ];
    const target = new Select({ options: targets, label: t("field_target"), allowClear: false });
    return { node: label(t("field_target"), target.node), get: () => (target.value ? { target: target.value } : {}) };
  }
  return { node: null, get: () => ({}) };
}

/** A new field; an own table's gets its ID from the server, so none is asked. */
export async function addField(app, collId) {
  const { store } = app;
  const own = Boolean(store.collections.get(collId)?.own);
  const types = store.catalog.field_types.map((ft) => ({ id: ft.id, label: title(ft.title) || ft.id, hint: ft.id }));
  const name = el("input", { class: "input input-wide", maxlength: "100", autofocus: true, "aria-label": t("name") });
  const id = el("input", { class: "input input-wide input-mono", maxlength: "40", "aria-label": t("field_id") });
  const required = el("input", { type: "checkbox", class: "checkbox" });
  const extra = el("div", {});
  const error = el("div", { class: "field-error", role: "alert" });
  let options = optionsFor(app, "core.text");
  let idTouched = false;
  name.addEventListener("input", () => {
    if (!idTouched) id.value = idFromTitle(name.value);
  });
  id.addEventListener("input", () => (idTouched = true));
  const type = new Select({
    options: types,
    value: "core.text",
    label: t("field_type"),
    allowClear: false,
    onChange: (v) => {
      options = optionsFor(app, v);
      fill(extra, options.node);
    },
  });
  return openDialog({
    title: t("field_new"),
    body: el(
      "div",
      { class: "form" },
      label(t("name"), name),
      label(t("field_type"), type.node),
      extra,
      own ? null : el("label", { class: "field" }, el("span", { class: "field-label" }, t("field_id")), id, el("span", { class: "field-hint" }, t("field_id_hint"))),
      el("label", { class: "check-row" }, required, el("span", {}, t("field_required"))),
      error,
    ),
    actions: [
      { label: t("cancel") },
      {
        label: t("create"),
        primary: true,
        run: async () => {
          const c = store.collections.get(collId);
          const field = { type: type.value, title: name.value.trim(), required: required.checked, ...options.get() };
          if (!own) field.id = id.value.trim();
          try {
            store.putCollection(await api.post(store.path(`/collections/${collId}/fields`), { revision: c.revision, field }));
            // Rights are per field: the new one is readable only after they are read again.
            await store.refreshRights();
          } catch (e) {
            error.textContent = errorText(e);
            return false;
          }
        },
      },
    ],
  });
}

export async function change(app, collId, fieldId, body) {
  const { store } = app;
  const c = store.collections.get(collId);
  store.putCollection(await api.patch(store.path(`/collections/${collId}/fields/${fieldId}`), { revision: c.revision, ...body }));
}

export async function remove(app, collId, f) {
  const { store } = app;
  const ok = await confirmDialog(t("field_delete"), t("field_delete_text", { name: title(f.title) }), { confirm: t("delete"), danger: true });
  if (!ok) return;
  const c = store.collections.get(collId);
  try {
    store.putCollection(await api.del(store.path(`/collections/${collId}/fields/${f.id}`), { revision: c.revision }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

function fieldRows(app, collId) {
  const { store } = app;
  const c = store.collections.get(collId);
  if (!c?.fields.length) return el("p", { class: "text-muted" }, t("own_fields_none"));
  const typeName = (id) => title(store.types.get(id)?.title) || id;
  return el(
    "table",
    { class: "table" },
    el("thead", {}, el("tr", {}, el("th", {}, t("name")), el("th", {}, t("field_id")), el("th", {}, t("field_type")), el("th", {}, t("field_required")), el("th", {}))),
    el(
      "tbody",
      {},
      c.fields.map((f) => {
        const req = el("input", {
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
        return el(
          "tr",
          {},
          el("td", {}, title(f.title)),
          el("td", { class: "input-mono" }, f.id),
          el("td", {}, typeName(f.type)),
          el("td", {}, req),
          el(
            "td",
            { class: "table-actions" },
            el("button", { type: "button", class: "btn btn-ghost", onclick: () => nameDialog(t("rename"), title(f.title), (name) => change(app, collId, f.id, { title: name })) }, t("rename")),
            el("button", { type: "button", class: "btn btn-ghost btn-danger", onclick: () => remove(app, collId, f) }, t("delete")),
          ),
        );
      }),
    ),
  );
}

/** The list of own fields with their actions; redrawn after every change. */
export async function userFieldsDialog(app, collId) {
  const { store } = app;
  const list = el("div", {}, fieldRows(app, collId));
  const off = store.on("collections", (c) => {
    if (c?.id === collId) fill(list, fieldRows(app, collId));
  });
  const c = store.collections.get(collId);
  await openDialog({
    title: t("own_fields_of", { name: c.name }),
    wide: true,
    body: el("div", { class: "form" }, el("p", { class: "text-muted" }, t("own_fields_text")), list, el("div", {}, el("button", { type: "button", class: "btn", onclick: () => addField(app, collId) }, icon("plus"), t("field_new")))),
    actions: [{ label: t("close"), primary: true }],
  });
  off();
}
