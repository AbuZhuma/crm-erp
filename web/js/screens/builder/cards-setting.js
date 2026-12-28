// Settings of a flashcards block in the builder (docs/078): how many new cards a day, and
// which records of the table are cards — one condition on a choice or a label field.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { Select } from "../../ui/select.js";

const NEW_PER_DAY = 20;
const MAX_NEW = 200;
const KINDS = { "core.choice": "eq", "core.multi": "contains" };

function newPerDay(block, save) {
  const input = el("input", { class: "input", type: "number", min: "1", max: String(MAX_NEW), inputmode: "numeric", value: block.new_per_day ?? "", placeholder: String(NEW_PER_DAY), "aria-label": t("cards_new_per_day") });
  input.addEventListener("change", () => {
    const n = Number(input.value);
    if (!input.value.trim()) return save({ new_per_day: undefined });
    if (Number.isInteger(n) && n >= 1 && n <= MAX_NEW) save({ new_per_day: n === NEW_PER_DAY ? undefined : n });
  });
  return el("label", { class: "field" }, el("span", { class: "field-label" }, t("cards_new_per_day")), input);
}

/** The value of the condition: a choice of the field's options, or free text for open labels. */
function valueControl(f, value, onChange) {
  if (f?.options?.length) {
    const s = new Select({ options: f.options.map((o) => ({ id: o.id, label: title(o.title) })), value: value ?? null, label: t("cards_where_value"), allowClear: false, onChange });
    return s.node;
  }
  const input = el("input", { class: "input", value: value ?? "", "aria-label": t("cards_where_value") });
  input.addEventListener("change", () => onChange(input.value.trim() || null));
  return input;
}

function condition(store, block, save) {
  const coll = Object.values(block.targets ?? {})[0];
  const fields = coll ? store.fieldsOf(coll).filter((f) => KINDS[f.type]) : [];
  if (!fields.length) return null;
  const now = block.where?.[0] ?? null;
  const set = (f, value) => save({ where: f && value ? [{ field: f.id, op: KINDS[f.type], value }] : undefined });
  // A field just picked waits for its value before anything is saved.
  const holder = el("div", { class: "field" });
  const show = (f, value) => {
    holder.replaceChildren();
    if (f) holder.append(el("span", { class: "field-label" }, t("cards_where_value")), valueControl(f, value, (v) => set(f, v)));
  };
  const pick = new Select({
    options: fields.map((f) => ({ id: f.id, label: title(f.title) })),
    value: now?.field ?? null,
    label: t("cards_where_field"),
    empty: t("cards_all"),
    onChange: (id) => {
      const f = fields.find((x) => x.id === id) ?? null;
      if (!f) return set(null, null);
      show(f, null);
    },
  });
  show(fields.find((f) => f.id === now?.field) ?? null, now?.value);
  return [el("div", { class: "field" }, el("span", { class: "field-label" }, t("cards_where_field")), pick.node), holder];
}

export function cardsSetting(store, block, save) {
  return [el("h4", { class: "props-sub" }, t("cards_settings")), newPerDay(block, save), condition(store, block, save), el("p", { class: "text-muted props-note" }, t("cards_settings_hint"))];
}
