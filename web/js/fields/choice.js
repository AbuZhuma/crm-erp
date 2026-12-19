// core.bool (yes / no / not set), core.choice (one of the field's options) and
// core.multi (several of them, a list of option IDs in the order of the options).

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { Select } from "../ui/select.js";

const bool = {
  format: (v) => (v ? t("yes") : t("no")),
  editor(field, value, ctx) {
    // A checkbox cannot say "not set"; for a required field there is no third state.
    const box = el("input", { type: "checkbox", class: "checkbox", checked: value === true, "aria-label": ctx.label });
    box.addEventListener("change", () => ctx.onChange?.());
    return {
      node: el("label", { class: "bool-field" }, box, el("span", {}, t("yes"))),
      get: () => ({ value: box.checked }),
      set: (v) => (box.checked = v === true),
      focus: () => box.focus(),
    };
  },
};

const options = (field) => (field.options ?? []).map((o) => ({ id: o.id, label: title(o.title) }));

const choice = {
  format: (v, field) => options(field).find((o) => o.id === v)?.label ?? v,
  /** The option ID as a class suffix, so statuses can have colors. */
  badge: true,
  editor(field, value, ctx) {
    const s = new Select({ options: options(field), value, label: ctx.label, allowClear: !field.required, onChange: () => ctx.onChange?.() });
    return { node: s.node, get: () => ({ value: s.value }), set: (v) => s.set(v), focus: () => s.node.focus() };
  },
};

const multi = {
  format: (v, field) => {
    const known = options(field);
    return v.map((id) => known.find((o) => o.id === id)?.label ?? id).join(", ");
  },
  editor(field, value, ctx) {
    const boxes = options(field).map((o) => {
      const box = el("input", { type: "checkbox", class: "checkbox", value: o.id, checked: (value ?? []).includes(o.id) });
      box.addEventListener("change", () => ctx.onChange?.());
      return { box, node: el("label", { class: "multi-option" }, box, el("span", {}, o.label)) };
    });
    const node = el("span", { class: "multi-field", role: "group", "aria-label": ctx.label }, boxes.map((b) => b.node));
    const get = () => {
      const picked = boxes.filter((b) => b.box.checked).map((b) => b.box.value);
      return { value: picked.length ? picked : null };
    };
    const set = (v) => boxes.forEach((b) => (b.box.checked = (v ?? []).includes(b.box.value)));
    return { node, get, set, focus: () => boxes[0]?.box.focus() };
  },
};

export default { bool, choice, multi };
