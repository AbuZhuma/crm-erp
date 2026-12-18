// Filters of a table: chips "Field op value ×" and a dialog to add one. Operations come
// from the catalog (the server's list for each type); the value is typed in the field's
// own editor, so a date gets the calendar and a reference gets the record search.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue, typeOf } from "../fields/index.js";
import { openDialog } from "../ui/dialog.js";
import { Select } from "../ui/select.js";

const NO_VALUE = new Set(["empty", "notempty"]);

export const opLabel = (op) => t(`op_${op}`);

/** A value from an editor as the API reads it in `f.<field>=<op>:<value>`. */
export function filterRaw(value) {
  if (value && typeof value === "object" && "amount" in value) return value.amount;
  return String(value);
}

/** Query parameters for a table state. Search is "contains" on the title field. */
export function listParams(state, titleField) {
  const params = [];
  if (state.sort) params.push(["sort", state.sort]);
  for (const f of state.filters) params.push([`f.${f.field}`, NO_VALUE.has(f.op) ? f.op : `${f.op}:${filterRaw(f.value)}`]);
  const q = state.q.trim();
  if (q && titleField?.ops.includes("contains")) params.push([`f.${titleField.id}`, `contains:${q}`]);
  return params;
}

function chip(f, field, ctx, onRemove) {
  const shown = NO_VALUE.has(f.op) ? "" : ` ${formatValue(field, f.value, ctx)}`;
  const text = `${title(field.title)} ${opLabel(f.op)}${shown}`;
  return el(
    "span",
    { class: "chip" },
    el("span", { class: "chip-text" }, text),
    el("button", { type: "button", class: "chip-remove", "aria-label": t("filter_remove", { name: text }), title: t("filter_remove", { name: text }), onclick: onRemove }, "×"),
  );
}

/** The chips of the current filters; `onChange(filters)` gets the new list. */
export function filterChips(filters, fields, ctx, onChange) {
  return filters.map((f, i) => {
    const field = fields.find((x) => x.id === f.field);
    return field ? chip(f, field, ctx, () => onChange(filters.filter((_, j) => j !== i))) : null;
  });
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
    editor = typeOf(field.type).editor({ ...field, required: false }, null, { ...ctx, label: t("filter_value") });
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
