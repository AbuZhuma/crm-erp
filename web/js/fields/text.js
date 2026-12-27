// core.text and core.long_text.

import { el } from "../core/dom.js";

function check(s, field) {
  if (s === "") return { value: null };
  const n = [...s].length;
  if (field.min_len && n < field.min_len) return { error: "v_min_len", params: { n: field.min_len } };
  if (field.max_len && n > field.max_len) return { error: "v_max_len", params: { n: field.max_len } };
  if (field.pattern && !new RegExp(`^(?:${field.pattern})$`, "u").test(s)) return { error: "v_pattern" };
  return { value: s };
}

/** The address a text field with a link template makes of a value (docs/068). */
export const linkOf = (field, v) => (field?.link && v ? field.link.replace("{}", encodeURIComponent(String(v))) : null);

const text = {
  format: (v) => String(v),
  cell: (v, field) => {
    const href = linkOf(field, v);
    return href ? el("a", { href, target: "_blank", rel: "noopener noreferrer" }, String(v)) : document.createTextNode(String(v));
  },
  editor(field, value, ctx) {
    const input = el("input", { class: "input", value: value ?? "", maxlength: field.max_len, "aria-label": ctx.label, autocomplete: "off" });
    input.addEventListener("input", () => ctx.onChange?.());
    return {
      node: input,
      get: () => check(input.value.trim(), field),
      set: (v) => (input.value = v ?? ""),
      focus: () => input.focus(),
    };
  },
};

const long = {
  // One line in a table cell; the whole text in the form.
  format: (v) => String(v).replace(/\s+/g, " "),
  editor(field, value, ctx) {
    const area = el("textarea", { class: "input textarea", rows: "5", maxlength: field.max_len, "aria-label": ctx.label });
    area.value = value ?? "";
    area.addEventListener("input", () => ctx.onChange?.());
    return {
      node: area,
      multiline: true,
      get: () => check(area.value.replace(/\s+$/, ""), field),
      set: (v) => (area.value = v ?? ""),
      focus: () => area.focus(),
    };
  },
};

export default { text, long };
