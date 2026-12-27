// Processes of the catalog (docs/021): their states and steps, and why a step cannot be
// taken now. The server decides every step; this only spares offering what it refuses.
// A record's state is a choice field, so its titles come from the schema's options.

import { t, title } from "./i18n.js";
import { matches, plan } from "../offline/local-query.js";

let defs = new Map();

/** Set once by the store with the package catalog. */
export function useCatalog(catalog) {
  defs = new Map((catalog.processes ?? []).map((p) => [p.id, p]));
}

export const processDef = (id) => defs.get(id);

/** Own processes (docs/058) come with their tables; known by ID like the catalog's. */
export function rememberProcess(def) {
  defs.set(def.id, def);
}

/** `process.<process>.<step>` → [process, step]; the step may be `*`. */
export function splitAtom(atom) {
  if (!atom?.startsWith("process.")) return null;
  const rest = atom.slice("process.".length);
  const at = rest.lastIndexOf(".");
  if (at <= 0 || !rest.slice(0, at).includes(".")) return null;
  return [rest.slice(0, at), rest.slice(at + 1)];
}

/** People's name of a step's permission, or null for other atoms. */
export function stepAtomLabel(atom) {
  if (atom === "process.*") return t("atom_process_all");
  const parts = splitAtom(atom);
  if (!parts) return null;
  const p = defs.get(parts[0]);
  const name = p ? title(p.title) : parts[0];
  if (parts[1] === "*") return t("atom_process_any", { process: name });
  const step = p?.transitions.find((s) => s.id === parts[1]);
  return `${name}: ${step ? title(step.title) : parts[1]}`;
}

/** Steps people take (not those the server takes by itself when their time comes). */
export const manualSteps = (p) => p.transitions.filter((s) => !s.after);

/** The options of the state field: id → title, in the order of the process's states. */
export function stateTitles(p, field) {
  const options = new Map((field?.options ?? []).map((o) => [o.id, title(o.title)]));
  return p.states.map((s) => ({ id: s.id, title: options.get(s.id) ?? s.id, final: s.final }));
}

/** May a field be changed by hand in `state`? The state field itself never. */
export function stateLets(p, state, fieldId, source = "fields") {
  if (source === "fields" && fieldId === p.field) return false;
  const edit = p.states.find((s) => s.id === state)?.edit ?? true;
  if (edit === true) return true;
  if (edit === false) return false;
  return source === "fields" && edit.includes(fieldId);
}

/**
 * Why `record` cannot take `step` now: null if it can. Reasons are shown as they are:
 * `{ key, field? }` with the i18n key of the reason.
 */
export function stepBlocker({ record, p, step, can, fields, online, lockedByOther }) {
  const state = record.fields?.[p.field];
  if (!step.from.includes(state)) return { key: "step_wrong_state" };
  if (!can) return { key: "step_no_right" };
  if (record.deleted_at) return { key: "record_in_trash" };
  if (lockedByOther) return { key: "err_locked" };
  if (!online) return { key: "step_offline" };
  const empty = step.needs.find((f) => record.fields?.[f] == null || record.fields[f] === "");
  if (empty) return { key: "step_needs", field: empty };
  if (step.when.length) {
    // The same filters as a list's; what cannot be checked here the server checks.
    const query = plan(step.when.map((w) => [`f.${w.field}`, w.value == null ? w.op : `${w.op}:${w.value}`]), fields);
    if (query && !matches(query, record)) return { key: "step_when" };
  }
  return null;
}
