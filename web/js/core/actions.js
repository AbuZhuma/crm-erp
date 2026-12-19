// Actions (docs/023) on the client: which can run on a record now and why not. The
// server decides again; this only keeps a button honest. Pure: tested with `node --test`.

import { t, title } from "./i18n.js";
import { matches, plan } from "../offline/local-query.js";

const PREFIX = "action.";
let defs = new Map();

/** Set once by the store with the package catalog; gives its actions by ID. */
export function useActions(catalog) {
  defs = new Map((catalog.actions ?? []).map((a) => [a.id, a]));
  return defs;
}

export const isActionAtom = (atom) => Boolean(atom?.startsWith(PREFIX));

/** People's name of an action's permission, or null for other atoms. */
export function actionAtomLabel(atom) {
  if (!isActionAtom(atom)) return null;
  if (atom === `${PREFIX}*`) return t("atom_action_all");
  const id = atom.slice(PREFIX.length);
  return t("atom_action", { action: title(defs.get(id)?.title) || id });
}

/**
 * Why `def` cannot run on `record` now: null if it can. `{ key, field? }` with the i18n
 * key of the reason, as for steps of processes.
 */
export function actionBlocker({ record, def, can, fields, online, lockedByOther, me }) {
  if (!can) return { key: "action_no_right" };
  if (record?.deleted_at) return { key: "record_in_trash" };
  if (lockedByOther) return { key: "err_locked" };
  if (!online) return { key: "action_offline" };
  if (!record) return null;
  const empty = (def.needs ?? []).find((f) => record.fields?.[f] == null || record.fields[f] === "");
  if (empty) return { key: "action_needs", field: empty };
  const where = def.where ?? [];
  if (where.length) {
    // The same filters as a list's; what cannot be checked here the server checks.
    const query = plan(where.map((w) => [`f.${w.field}`, w.value == null ? w.op : `${w.op}:${w.value}`]), fields, me);
    if (query && !matches(query, record)) return { key: "action_where" };
  }
  return null;
}
