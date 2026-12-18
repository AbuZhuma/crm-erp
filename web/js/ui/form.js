// A record form: one row per field (label, editor, error), checked as you go. Values are
// split the way the API wants them: schema fields in `fields`, user fields in `extra`.

import { el, uid } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue, makeEditor, typeOf } from "../fields/index.js";

const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

export class RecordForm {
  /**
   * `fields`: from `store.fieldsOf()`; `record`: `{ fields, extra }` or null for a new one;
   * `ctx`: `{ store, lang, tz }`; `onChange` runs on every edit (to enable "Save").
   */
  constructor(fields, record, ctx, { onChange } = {}) {
    this.rows = [];
    this.record = record;
    this.node = el("div", { class: "form record-form" });
    for (const field of fields) this.addRow(field, ctx, onChange);
  }

  initial(field) {
    return this.record?.[field.source]?.[field.id] ?? null;
  }

  addRow(field, ctx, onChange) {
    const id = uid("f");
    const label = title(field.title);
    const error = el("div", { class: "field-error", id: `${id}-err`, role: "alert" });
    const editable = field.write && typeOf(field.type).editor;
    let ed = null;
    let control;
    if (editable) {
      const row = { field, error };
      ed = makeEditor(field, this.initial(field), {
        ...ctx,
        label,
        onChange: () => {
          this.clear(row);
          onChange?.();
        },
      });
      control = ed.node;
      row.ed = ed;
      this.rows.push(row);
      control.addEventListener("focusout", (e) => {
        if (!control.contains(e.relatedTarget)) this.check(row);
      });
    } else {
      const shown = formatValue(field, this.initial(field), ctx);
      control = el("div", { class: "field-readonly" }, shown || "—");
      const later = typeOf(field.type).async;
      if (later && this.initial(field)) later(this.initial(field), ctx).then((s) => (control.textContent = s));
    }
    const head = el(
      "label",
      { class: "field-label" },
      label,
      field.required && editable ? el("span", { class: "field-required", "aria-hidden": "true" }, " *") : null,
      field.source === "extra" ? el("span", { class: "field-own", title: t("own_field") }, t("own_field_short")) : null,
    );
    const input = control.matches?.("input, textarea, button") ? control : control.querySelector?.("input, textarea, button");
    if (input) {
      input.id = id;
      input.setAttribute("aria-describedby", `${id}-err`);
      head.htmlFor = id;
    }
    this.node.append(el("div", { class: `field${ed?.multiline ? " field-wide" : ""}`, dataset: { field: `${field.source}.${field.id}` } }, head, control, error));
  }

  clear(row) {
    row.error.textContent = "";
    row.ed.node.classList.remove("is-invalid");
  }

  check(row) {
    const r = row.ed.get();
    if (r.error) {
      row.error.textContent = t(r.error, r.params);
      row.ed.node.classList.add("is-invalid");
    } else this.clear(row);
    return r;
  }

  /**
   * Values to send: all set values for a new record, only changed ones otherwise.
   * `null` if a value is invalid (errors are shown, the first one focused).
   */
  collect() {
    const out = { fields: {}, extra: {} };
    let bad = null;
    for (const row of this.rows) {
      const r = this.check(row);
      if (r.error) {
        bad ??= row;
        continue;
      }
      const { source, id } = row.field;
      if (this.record ? !same(r.value, this.initial(row.field)) : r.value !== null) out[source][id] = r.value;
    }
    if (bad) {
      bad.ed.focus();
      return null;
    }
    return out;
  }

  /** A refusal from the server: its message under the field it names, if we have it. */
  showServerError(err) {
    const row = this.rows.find((r) => err.field === `${r.field.source}.${r.field.id}`);
    if (!row) return false;
    row.error.textContent = err.message;
    row.ed.node.classList.add("is-invalid");
    row.ed.focus();
    return true;
  }

  focus() {
    this.rows[0]?.ed.focus();
  }
}
