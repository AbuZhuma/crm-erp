// The filter panel of a table (docs/032), under the button "Filter ▾ N" (filters.js),
// loaded on the first click. On top,
// the page's own filters — always on, changed only in the builder; below, the person's
// conditions, one row each: field, operation, value. A condition applies as soon as it is
// whole; one still being filled stays in the panel only.

import { el, debounce } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { typeOf } from "../fields/index.js";
import { popover } from "../ui/popover.js";
import { Select } from "../ui/select.js";
import { icon } from "../ui/icon.js";
import { NO_VALUE, filterText, fromRaw, opLabel, valueField } from "./filters.js";

/** Is a condition whole, so it can go to the server? */
export function isWhole(r) {
  if (!r.field || !r.op) return false;
  return NO_VALUE.has(r.op) || (r.value !== null && r.value !== undefined && r.value !== "");
}

/** The whole conditions, as the table keeps them. */
export const wholeOf = (rows) => rows.filter(isWhole).map(({ field, op, value }) => (NO_VALUE.has(op) ? { field, op, value: null } : { field, op, value }));

/**
 * Open the panel under `anchor`. `fixed`: the page's filters as files write them;
 * `filters`: the person's; `onChange(filters)` gets the whole ones after every change.
 */
export function openFilterPanel(anchor, { fields, fixed, filters, ctx, onChange }) {
  const usable = fields.filter((f) => f.ops.length && typeOf(f.type).editor);
  const rows = filters.map((f) => ({ ...f }));
  let sent = JSON.stringify(wholeOf(rows));
  const emit = () => {
    const whole = wholeOf(rows);
    const now = JSON.stringify(whole);
    if (now === sent) return;
    sent = now;
    onChange(whole);
  };
  const list = el("div", { class: "fp-rows" });
  const draw = () => list.replaceChildren(...(rows.length ? rows.map((r) => rowNode(r)) : [el("p", { class: "fp-none text-muted" }, t("filters_none"))]));

  const rowNode = (r) => {
    const node = el("div", { class: "fp-row" });
    const redraw = () => node.replaceWith(rowNode(r));
    const field = usable.find((f) => f.id === r.field) ?? null;
    const fieldSelect = new Select({
      options: usable.map((f) => ({ id: f.id, label: title(f.title) })),
      value: r.field,
      label: t("filter_field"),
      allowClear: false,
      onChange: (id) => {
        const f = usable.find((x) => x.id === id);
        Object.assign(r, { field: id, op: f?.ops[0] ?? null, value: null });
        redraw();
        emit();
      },
    });
    const opSelect = field
      ? new Select({
          options: field.ops.map((o) => ({ id: o, label: opLabel(o) })),
          value: r.op,
          label: t("filter_op"),
          allowClear: false,
          onChange: (op) => {
            r.op = op;
            if (NO_VALUE.has(op)) r.value = null;
            redraw();
            emit();
          },
        }).node
      : el("span");
    const remove = el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("filter_remove", { name: field ? filterText(r, field, ctx) : "" }), onclick: () => (rows.splice(rows.indexOf(r), 1), draw(), emit()) }, "×");
    node.append(fieldSelect.node, opSelect, valueSlot(r, field), remove);
    return node;
  };

  const valueSlot = (r, field) => {
    if (!field || !r.op || NO_VALUE.has(r.op)) return el("span");
    const vf = valueField(field);
    let editor = null;
    const read = () => {
      const g = editor?.get();
      if (!g || g.error) return;
      r.value = g.value;
      emit();
    };
    const later = debounce(read, 400);
    editor = typeOf(vf.type).editor({ ...vf, required: false }, r.value, { ...ctx, label: t("filter_value"), filter: true, onChange: later });
    editor.node.addEventListener("change", read);
    return el("div", { class: "fp-value" }, editor.node);
  };

  const add = () => {
    rows.push({ field: null, op: null, value: null });
    draw();
    list.lastElementChild?.querySelector("button, input")?.focus();
  };
  const fixedRows = fixed
    .map((f) => {
      const field = fields.find((x) => x.id === f.field);
      return field ? el("li", {}, filterText({ ...f, value: fromRaw(field, f.value) }, field, ctx)) : null;
    })
    .filter(Boolean);
  draw();
  let pop = null;
  const box = el(
    "div",
    { class: "fp", role: "dialog", "aria-label": t("filter") },
    fixedRows.length ? el("section", { class: "fp-fixed" }, el("h3", { class: "fp-head" }, t("filters_page")), el("ul", { class: "fp-fixed-list" }, fixedRows)) : null,
    el("section", {}, el("h3", { class: "fp-head" }, t("filters_own")), list, el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: add }, icon("plus"), t("filter_condition"))),
    el(
      "div",
      { class: "fp-foot" },
      el("button", { type: "button", class: "btn", onclick: () => (rows.splice(0), draw(), emit()) }, t("clear")),
      el("button", { type: "button", class: "btn btn-primary", onclick: () => pop?.close() }, t("filter_done")),
    ),
  );
  anchor.setAttribute("aria-expanded", "true");
  pop = popover(anchor, box, { className: "popover-filter", onClose: () => anchor.setAttribute("aria-expanded", "false") });
  if (!rows.length) add();
  return pop;
}
