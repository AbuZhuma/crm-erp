// Field types on the client: how a value is shown and edited. One module per family,
// keyed by type ID. The server checks every value again; these checks only answer early.
//
// A type: `format(value, field, ctx)` → text; `editor(field, value, ctx)` → `{ node,
// get(), set(value), focus() }`, where `get()` is `{ value }` or `{ error, params }`;
// `align` ("end" for numbers). Optional: `view(value, ctx)` → a node for a read-only card,
// `cell(value, field, ctx)` → a node for a table cell, with `short(value)` the text the
// column is fitted to.

import text from "./text.js";
import number from "./number.js";
import money, { currency } from "./money.js";
import time from "./time.js";
import choice from "./choice.js";
import ref from "./ref.js";
import member from "./member.js";
import repeat from "./repeat.js";
import file from "./file.js";

const TYPES = {
  "core.text": text.text,
  "core.long_text": text.long,
  "core.integer": number.integer,
  "core.decimal": number.decimal,
  "core.duration": number.duration,
  "core.money": money,
  "core.currency": currency,
  "core.date": time.date,
  "core.datetime": time.datetime,
  "core.bool": choice.bool,
  "core.choice": choice.choice,
  "core.multi": choice.multi,
  "core.ref": ref,
  "core.member": member,
  "core.time": time.clock,
  "core.repeat": repeat,
  "core.file": file,
};

/** A type this client does not know is shown as text and not edited. */
const UNKNOWN = {
  format: (v) => (v === null || v === undefined ? "" : typeof v === "object" ? JSON.stringify(v) : String(v)),
  editor: null,
};

export const typeOf = (id) => TYPES[id] ?? UNKNOWN;

export function formatValue(field, value, ctx) {
  if (value === null || value === undefined || value === "") return "";
  return typeOf(field.type).format(value, field, ctx);
}

/** An editor with the "required" check on top of the type's own. */
export function makeEditor(field, value, ctx) {
  const type = typeOf(field.type);
  if (!type.editor) return null;
  const ed = type.editor(field, value ?? null, ctx);
  const get = ed.get;
  ed.get = () => {
    const r = get();
    if (!r.error && field.required && (r.value === null || r.value === undefined)) return { error: "v_required" };
    return r;
  };
  return ed;
}
