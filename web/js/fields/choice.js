// core.bool (yes / no / not set), core.choice (one of the field's options) and
// core.multi (several of them, a list of option IDs in the order of the options). An
// open choice (docs/027) also takes a value of one's own, and offers back the values the
// table already has.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { get } from "../core/api.js";
import { Select } from "../ui/select.js";

const bool = {
  format: (v) => (v ? t("yes") : t("no")),
  editor(field, value, ctx) {
    if (ctx.filter) return boolFilter(value, ctx);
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

/** In a filter an unticked box would read as nothing chosen: «Да» and «Нет» are said outright. */
function boolFilter(value, ctx) {
  const s = new Select({
    options: [{ id: "true", label: t("yes") }, { id: "false", label: t("no") }],
    value: value === true || value === false ? String(value) : null,
    label: ctx.label,
    allowClear: false,
    onChange: () => ctx.onChange?.(),
  });
  return {
    node: s.node,
    get: () => ({ value: s.value === null ? null : s.value === "true" }),
    set: (v) => s.set(v === true || v === false ? String(v) : null),
    focus: () => s.node.focus(),
  };
}

const options = (field) => (field.options ?? []).map((o) => ({ id: o.id, label: title(o.title) }));

/** The values the table already has for an open choice, read once per editor. */
function usedValues(field, ctx) {
  let got = null;
  const ws = ctx.store?.ws?.id;
  return () => {
    if (!ws || !field.collection) return Promise.resolve([]);
    got ??= get(`/workspaces/${ws}/collections/${field.collection}/values/${field.id}`)
      .then((r) => r.values.map((v) => v.value))
      .catch(() => []);
    return got;
  };
}

/** Options, then the table's own values not yet `taken`, matching `q`. */
function offered(field, used, taken = []) {
  const base = options(field);
  return async (q) => {
    const own = (await used()).filter((v) => !base.some((o) => o.id === v)).map((v) => ({ id: v, label: v }));
    return [...base, ...own].filter((o) => !taken.includes(o.id) && o.label.toLowerCase().includes(q));
  };
}

const choice = {
  format: (v, field) => options(field).find((o) => o.id === v)?.label ?? v,
  /** The option ID as a class suffix, so statuses can have colors. */
  badge: true,
  editor(field, value, ctx) {
    const onChange = () => ctx.onChange?.();
    const open = field.open ? { load: offered(field, usedValues(field, ctx)), adds: true } : { options: options(field) };
    const s = new Select({ ...open, value, label: ctx.label, allowClear: !field.required, onChange });
    if (field.open && value !== null && value !== undefined) s.remember(options(field).find((o) => o.id === value) ?? { id: value, label: value });
    return { node: s.node, get: () => ({ value: s.value }), set: (v) => s.set(v), focus: () => s.node.focus() };
  },
};

const multi = {
  format: (v, field) => {
    const known = options(field);
    return v.map((id) => known.find((o) => o.id === id)?.label ?? id).join(", ");
  },
  editor(field, value, ctx) {
    const option = (o, checked) => {
      const box = el("input", { type: "checkbox", class: "checkbox", value: o.id, checked });
      box.addEventListener("change", () => ctx.onChange?.());
      return { box, node: el("label", { class: "multi-option" }, box, el("span", {}, o.label)) };
    };
    const start = value ?? [];
    const base = options(field);
    const own = field.open ? start.filter((v) => !base.some((o) => o.id === v)).map((v) => ({ id: v, label: v })) : [];
    const boxes = [...base, ...own].map((o) => option(o, start.includes(o.id)));
    const node = el("span", { class: "multi-field", role: "group", "aria-label": ctx.label }, boxes.map((b) => b.node));
    if (field.open) {
      // A value of one's own, or one the table already has, joins the list checked.
      const taken = () => boxes.map((b) => b.box.value);
      const used = usedValues(field, ctx);
      const adder = new Select({
        label: t("choice_more"),
        empty: t("choice_more"),
        allowClear: false,
        adds: true,
        load: (q) => offered(field, used, taken())(q),
        onChange: (v) => {
          if (!v) return;
          const b = option({ id: v, label: v }, true);
          boxes.push(b);
          adder.node.before(b.node);
          adder.set(null);
          ctx.onChange?.();
        },
      });
      adder.node.classList.add("multi-add");
      node.append(adder.node);
    }
    const get = () => {
      const picked = boxes.filter((b) => b.box.checked).map((b) => b.box.value);
      return { value: picked.length ? picked : null };
    };
    const set = (v) => boxes.forEach((b) => (b.box.checked = (v ?? []).includes(b.box.value)));
    return { node, get, set, focus: () => boxes[0]?.box.focus() ?? node.querySelector("button")?.focus() };
  },
};

export default { bool, choice, multi };
