// A record form: one row per field (label, editor, error), checked as you go. Values are
// split the way the API wants them: schema fields in `fields`, user fields in `extra`.
// With a layout (a form of the section), fields go into titled groups of 1–3 columns;
// fields the layout leaves out are not shown (docs/083), except those a new record needs.
// The main field — the record's name — is drawn larger.

import { el, uid } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue, makeEditor, typeOf } from "../fields/index.js";

const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

export class RecordForm {
  /**
   * `fields`: from `store.fieldsOf()`; `record`: `{ fields, extra }` or null for a new one;
   * `ctx`: `{ store, lang, tz }`; `onChange` runs on every edit (to enable "Save");
   * `groups`: `[{ title, columns, fields: [ids] }]` or null for every field in order;
   * `start`: values a new record begins with, by field ID (sent like typed ones);
   * `main`: the ID of the field that names the record.
   */
  constructor(fields, record, ctx, { onChange, groups = null, start = null, main = null } = {}) {
    this.rows = [];
    this.main = main;
    this.record = record;
    this.start = record ? null : start;
    this.node = el("div", { class: "form record-form" });
    if (!groups) {
      for (const field of fields) this.addRow(field, ctx, onChange, this.node);
      return;
    }
    const placed = new Set();
    const group = (heading, columns, list) => {
      if (!list.length) return;
      const box = el("div", { class: `form-grid form-cols-${columns}` });
      this.node.append(el("section", { class: "form-group" }, el("h3", { class: "form-group-title" }, heading), box));
      for (const field of list) this.addRow(field, ctx, onChange, box);
    };
    for (const g of groups) {
      const list = g.fields.map((id) => fields.find((f) => f.id === id)).filter(Boolean);
      list.forEach((f) => placed.add(f.id));
      group(title(g.title), g.columns ?? 1, list);
    }
    group(t("form_other"), 1, fields.filter((f) => !placed.has(f.id) && f.required && f.write));
  }

  initial(field) {
    return this.record?.[field.source]?.[field.id] ?? this.start?.[field.id] ?? null;
  }

  addRow(field, ctx, onChange, parent) {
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
      // A type may show its value as more than text: files as links (docs/034).
      const view = typeOf(field.type).view?.(this.initial(field), ctx);
      const shown = view ?? (formatValue(field, this.initial(field), ctx) || "—");
      control = el("div", { class: "field-readonly" }, shown);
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
    const cls = ["field", ed?.multiline ? "field-wide" : "", field.id === this.main ? "field-main field-wide" : ""].filter(Boolean).join(" ");
    parent.append(el("div", { class: cls, dataset: { field: `${field.source}.${field.id}` } }, head, control, error));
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

  /**
   * Bring the field `source.id` into view and mark it for a second; an editable one gets
   * the cursor, at the end of its text (docs/039). False if the form has no such field.
   */
  focusField(key) {
    const box = this.node.querySelector(`.field[data-field="${CSS.escape(key)}"]`);
    if (!box) return false;
    box.scrollIntoView({ block: "nearest" });
    box.classList.add("is-located");
    clearTimeout(this.locatedTimer);
    this.locatedTimer = setTimeout(() => box.classList.remove("is-located"), 1000);
    const row = this.rows.find((r) => `${r.field.source}.${r.field.id}` === key);
    if (!row) return true;
    row.ed.focus();
    const input = document.activeElement;
    // Number and date inputs have no caret position to set.
    const caret = input?.tagName === "TEXTAREA" || (input?.tagName === "INPUT" && /^(text|search|url|email|tel)$/.test(input.type));
    if (box.contains(input) && caret) {
      const end = input.value.length;
      input.setSelectionRange(end, end);
    }
    return true;
  }
}
