// Records of a widget's source (docs/023), for a list or a countdown: its conditions,
// its order and how many, read through the same list API as a table, with the member's
// rights. `me` in a member condition is the one who looks.

import * as api from "../core/api.js";
import { listParams } from "../screens/filters.js";
import { sortParam } from "../screens/table-state.js";

/** The collection the source's target is bound to on this block. */
export const sourceCollection = (w) => w.block.targets[w.def.source.target];

/** `extra`: more conditions, as files write them; `sort` instead of the source's. */
export async function sourceRecords(w, { extra = [], sort = null } = {}) {
  const src = w.def.source;
  const coll = sourceCollection(w);
  const params = listParams({ sort: null, filters: [], q: "" }, null, [...(src.where ?? []), ...extra]);
  const order = sort ?? sortParam(src.sort);
  if (order) params.push(["sort", order]);
  params.push(["limit", String(src.limit)]);
  const page = await api.get(w.app.store.path(`/collections/${coll}/records`), params);
  return { coll, items: page.items };
}
