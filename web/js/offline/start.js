// Working without a connection, as the workspace application starts (docs/019): the
// person's database on this device, the table copies and the changes waiting to be
// sent. Without IndexedDB (a private window in some browsers) the app works online
// only: `app.copies` and `app.outbox` are then null.

import { Idb } from "./idb.js";
import { Copies } from "./copies.js";
import { Outbox } from "./outbox.js";

/** Opened while the strings and the catalog load, so the first screen waits for nothing. */
export function openDb(boot) {
  return Idb.open(boot.user.public_id).catch(() => null);
}

export async function startOffline(store, db) {
  if (!db) return { copies: null, outbox: null };
  const copies = new Copies(store, db);
  const outbox = new Outbox(store, db, copies);
  await outbox.load();
  copies.sweep().catch((e) => console.warn("offline: sweep", e));
  // Ask the browser not to clear this site's data when space runs low.
  navigator.storage?.persist?.().catch(() => {});
  return { copies, outbox };
}
