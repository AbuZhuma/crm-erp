// What a notebook block (docs/091) works with: the long text it shows, the choice field
// that parts it, the order of its feed, and the list API parameters that go with them.
// A setting the block does not name is found in the table.

import * as api from "../../core/api.js";

/** The block's text, parts and order, or null when the table has no long text or no choice. */
export function notebookSettings(store, block, view) {
  const fields = store.fieldsOf(block.collection);
  const long = fields.filter((f) => f.type === "core.long_text");
  const choices = fields.filter((f) => f.type === "core.choice");
  const text = long.find((f) => f.id === block.text) ?? long.find((f) => f.notebook) ?? long[0];
  const by = choices.find((f) => f.id === block.group_by) ?? choices[0];
  if (!text || !by) return null;
  const sortOf = block.sort ?? view.sort ?? null;
  const first = store.titleField(block.collection);
  const sort = sortOf ? `${sortOf.dir === "desc" ? "-" : ""}${sortOf.field}` : first ? first.id : "created_at";
  const date = fields.find((f) => f.type === "core.date") ?? null;
  return { fields, text, by, sort, date, filters: block.filters ?? view.filters ?? [] };
}

/** List API pairs of the block's own filters. */
export function filterParams(filters) {
  return filters.map((f) => [`f.${f.field}`, f.value === undefined || f.value === null ? f.op : `${f.op}:${f.value}`]);
}

const PAGE = 500;
/** The part of records with no option chosen. */
export const NONE = "-";

/** Every record of the list, page after page. */
export async function listAll(store, collId, params) {
  const out = [];
  let cursor = null;
  do {
    const page = await api.get(store.path(`/collections/${collId}/records`), [...params, ["limit", String(PAGE)], ...(cursor ? [["cursor", cursor]] : [])]);
    out.push(...page.items);
    cursor = page.next_cursor;
  } while (cursor);
  return out;
}
