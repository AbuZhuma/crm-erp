// Filters: the query parameters of a table, a filter as text, the button of the filter
// panel (filter-panel.js, loaded on click), and for the builder chips "Field op value ×"
// with a dialog to add one. Operations come from the catalog (the server's list for each
// type); the value is typed in the field's own editor, so a date gets the calendar and a
// reference gets the record search.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue, typeOf } from "../fields/index.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";
import { icon } from "../ui/icon.js";

export const NO_VALUE = new Set(["empty", "notempty"]);

export const opLabel = (op) => t(`op_${op}`);

/** The field as its filter value is typed and shown: one option of a multiple choice. */
export const valueField = (field) => (field.type === "core.multi" ? { ...field, type: "core.choice" } : field);

/** A value from an editor as the API reads it in `f.<field>=<op>:<value>`. */
export function filterRaw(value) {
  if (value && typeof value === "object" && "amount" in value) return value.amount;
  return String(value);
}

/**
 * Query parameters for a table state. Search is "contains" on the title field. `fixed`:
 * filters of the view or block, as files write them (`{ field, op, value: "raw" }`).
 */
export function listParams(state, titleField, fixed = []) {
  const params = [];
  if (state.sort) params.push(["sort", state.sort]);
  for (const f of fixed) params.push([`f.${f.field}`, f.value === undefined || f.value === null ? f.op : `${f.op}:${f.value}`]);
  for (const f of state.filters) params.push([`f.${f.field}`, NO_VALUE.has(f.op) ? f.op : `${f.op}:${filterRaw(f.value)}`]);
  const q = state.q.trim();
  if (q && titleField?.ops.includes("contains")) params.push([`f.${titleField.id}`, `contains:${q}`]);
  return params;
}

/** "Field op value", as a filter reads to a person. */
export function filterText(f, field, ctx) {
  const shown = NO_VALUE.has(f.op) ? "" : ` ${formatValue(valueField(field), f.value, ctx)}`;
  return `${title(field.title)} ${opLabel(f.op)}${shown}`;
}

function chip(f, field, ctx, onRemove) {
  const text = filterText(f, field, ctx);
  return el(
    "span",
    { class: "chip" },
    el("span", { class: "chip-text" }, text),
    el("button", { type: "button", class: "chip-remove", "aria-label": t("filter_remove", { name: text }), title: t("filter_remove", { name: text }), onclick: onRemove }, "×"),
  );
}

/** A value as a file writes it in a filter, back into what the field's display takes. */
export function fromRaw(field, raw) {
  if (field.type === "core.bool") return raw === "true";
  if (field.type === "core.integer" || field.type === "core.duration") return Number(raw);
  if (field.type === "core.money") return { amount: raw, currency: "" };
  return raw;
}

/** Ask for one filter; resolves to `{ field, op, value }` or null. */
export async function askFilter(fields, ctx) {
  const usable = fields.filter((f) => f.ops.length && typeOf(f.type).editor);
  const slot = el("div", { class: "field" });
  const opSlot = el("div", { class: "field" });
  const error = el("div", { class: "field-error", role: "alert" });
  let field = null;
  let op = null;
  let editor = null;
  const drawValue = () => {
    slot.replaceChildren();
    editor = null;
    if (!field || !op || NO_VALUE.has(op)) return;
    const vf = valueField(field);
    editor = typeOf(vf.type).editor({ ...vf, required: false }, null, { ...ctx, label: t("filter_value"), filter: true });
    slot.append(el("span", { class: "field-label" }, t("filter_value")), editor.node);
  };
  const pickField = (id) => {
    field = usable.find((f) => f.id === id) ?? null;
    op = field?.ops[0] ?? null;
    const ops = new Select({ options: (field?.ops ?? []).map((o) => ({ id: o, label: opLabel(o) })), value: op, label: t("filter_op"), allowClear: false, onChange: (v) => ((op = v), drawValue()) });
    opSlot.replaceChildren(el("span", { class: "field-label" }, t("filter_op")), ops.node);
    drawValue();
  };
  const fieldSelect = new Select({ options: usable.map((f) => ({ id: f.id, label: title(f.title) })), label: t("filter_field"), allowClear: false, onChange: pickField });
  return openDialog({
    title: t("filter_add"),
    body: el("div", { class: "form" }, el("div", { class: "field" }, el("span", { class: "field-label" }, t("filter_field")), fieldSelect.node), opSlot, slot, error),
    actions: [
      { label: t("cancel") },
      {
        label: t("apply"),
        primary: true,
        run: () => {
          if (!field) return (error.textContent = t("v_required")), false;
          if (!editor) return { field: field.id, op, value: null };
          const r = editor.get();
          if (r.error || r.value === null) {
            error.textContent = t(r.error ?? "v_required", r.params);
            return false;
          }
          return { field: field.id, op, value: r.value };
        },
      },
    ],
  }).then((r) => (r && typeof r === "object" ? r : null));
}

/** A filter from `askFilter` as files and blocks write it: the value a raw string. */
export function rawFilter(f) {
  return NO_VALUE.has(f.op) ? { field: f.field, op: f.op } : { field: f.field, op: f.op, value: filterRaw(f.value) };
}

/** Chips of filters written as files write them, each with "×" (the builder). */
export function rawChips(filters, fields, ctx, onChange) {
  return filters.map((f, i) => {
    const field = fields.find((x) => x.id === f.field);
    return field ? chip({ ...f, value: fromRaw(field, f.value) }, field, ctx, () => onChange(filters.filter((_, j) => j !== i))) : null;
  });
}

/** The button: `set(n)` shows how many own conditions there are, lit while some are. */
export function filterButton(onClick) {
  const count = el("span", { class: "cv-filter-count", hidden: true });
  const node = el("button", { type: "button", class: "btn btn-ghost cv-filter", "aria-haspopup": "dialog", "aria-expanded": "false", onclick: () => onClick(node) }, icon("filter"), t("filter"), count, icon("chevron-down"));
  const set = (n) => {
    node.classList.toggle("is-on", n > 0);
    count.hidden = n === 0;
    count.textContent = String(n);
  };
  return { node, set };
}
