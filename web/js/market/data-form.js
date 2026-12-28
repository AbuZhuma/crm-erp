// The form of a data package (docs/079): its questions drawn with the editors of the
// record form, each answer checked as one types; `answers()` gives what the API takes.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { makeEditor } from "../fields/index.js";

/** The type of field each kind of question is asked with. */
/** Digits after the point a number may have: the decimal editor compares at this scale. */
const SCALE = 2;

const TYPES = { date: "core.date", number: "core.decimal", choice: "core.choice", multi: "core.multi", bool: "core.bool" };

/** The Monday a week starting today or later begins. */
export function nextMonday(today = new Date()) {
  const d = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  const back = (d.getDay() + 6) % 7;
  if (back) d.setDate(d.getDate() + 7 - back);
  const pad = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

function start(q) {
  if (q.kind === "date" && q.default === "next_monday") return nextMonday();
  if (q.kind === "number" && typeof q.default === "number") return q.default.toFixed(SCALE);
  return q.default ?? (q.kind === "multi" ? [] : q.kind === "bool" ? false : null);
}

/** The question as a field its editor understands. */
function asField(q) {
  const f = { id: q.id, type: TYPES[q.kind], title: q.label, required: q.kind !== "multi" && q.kind !== "bool", write: true };
  if (q.kind === "number") Object.assign(f, { scale: SCALE, min: q.min?.toFixed(SCALE), max: q.max?.toFixed(SCALE) });
  if (q.kind === "choice" || q.kind === "multi") f.options = q.options.map((o) => ({ id: o.id, title: o.label }));
  return f;
}

/** `ctx`: `{ lang, tz }`; `onChange` runs after each edit. */
export function dataForm(form, ctx, onChange) {
  const rows = form.map((q) => {
    const error = el("div", { class: "field-error", role: "alert" });
    const ed = makeEditor(asField(q), start(q), { ...ctx, label: title(q.label), onChange: () => ((error.textContent = ""), onChange?.()) });
    const hint = q.hint ? el("p", { class: "text-muted mk-hint" }, title(q.hint)) : null;
    return { q, ed, error, node: el("div", { class: "field" }, el("span", { class: "field-label" }, title(q.label)), ed.node, hint, error) };
  });
  const answers = () => {
    const out = {};
    let ok = true;
    for (const r of rows) {
      const v = r.ed.get();
      if (v.error) {
        r.error.textContent = t(v.error, v.params);
        ok = false;
        continue;
      }
      out[r.q.id] = r.q.kind === "number" && v.value !== null ? Number(v.value) : v.value;
    }
    return ok ? out : null;
  };
  return { node: el("div", { class: "form mk-data-form" }, rows.map((r) => r.node)), answers };
}
