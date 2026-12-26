// A collection view without a connection (docs/019): rows from the copy on this device,
// searched, filtered and sorted there as the server would (offline/local-query.js).

import { dayIn } from "../core/ranges.js";

/** A page like the server's, from the device; null if the copy cannot answer. */
export async function localPage(view) {
  const copies = view.app.copies;
  if (!copies) return null;
  const items = await copies.query(view.id, view.params(), view.fields, view.app.store.mine?.member_id, dayIn(view.app.ctx.tz)).catch(() => null);
  return items && { items, next_cursor: null };
}

/** Marks of a row: open in the panel, edited by someone else, own change not sent. */
export function rowMarks(view, row) {
  const { store } = view.app;
  let c = row.id === view.openId ? "is-open" : "";
  if (store.lockedByOther("record", row.id)) c += " is-locked";
  if (store.pending?.has(row.id)) c += " is-pending";
  if (view.live.misfits.has(row.id)) c += " is-misfit";
  return c;
}
