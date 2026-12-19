// Record changes without a connection (docs/019): the change waits on the device
// (offline/outbox.js) and the record shows it at once, marked "not sent". The record
// keeps the revision the change started from; the outbox brings it to the server's.

const nowIso = () => new Date().toISOString();

/** A command that failed for want of a connection: it may have reached the server or not. */
export const noConnection = (e) => e?.status === 0;

/** Can changes wait on this device? (Not where IndexedDB is unavailable.) */
export const canQueue = (app) => Boolean(app.outbox && app.copies);

/** Changes of a record already waiting go first, so the next one waits behind them. */
export const mustQueue = (app, id) => canQueue(app) && app.outbox.has(id);

async function queue(app, change, local, gone = false) {
  await app.outbox.add(change);
  await app.copies.putOwn(local);
  app.store.emit(gone ? "record-gone" : "record", local, { own: true });
  return local;
}

/** `body` already carries the ID made on this device. */
export function queueCreate(app, collId, body, key) {
  const { store } = app;
  const me = store.mine.member_id;
  const at = nowIso();
  const empty = Object.fromEntries(store.fieldsOf(collId).filter((f) => f.source === "fields").map((f) => [f.id, null]));
  // The server starts a new record in each process's first state; so does the copy.
  for (const p of store.processesOf(collId)) empty[p.field] = p.initial;
  const local = { id: body.id, collection_id: collId, revision: 1, owner: me, created_at: at, created_by: me, updated_at: at, updated_by: me, deleted_at: null, fields: { ...empty, ...body.fields }, extra: { ...body.extra }, pending: true };
  const path = store.path(`/collections/${collId}/records`);
  return queue(app, { op: "create", record_id: body.id, collection_id: collId, method: "POST", path, body, key }, local);
}

export function queueUpdate(app, record, change, key) {
  const { store } = app;
  const local = {
    ...record,
    fields: { ...record.fields, ...change.fields },
    extra: { ...record.extra, ...change.extra },
    updated_at: nowIso(),
    updated_by: store.mine.member_id,
    pending: true,
  };
  const body = { revision: record.revision, ...change };
  return queue(app, { op: "update", record_id: record.id, collection_id: record.collection_id, method: "PATCH", path: store.path(`/records/${record.id}`), body, key }, local);
}

export function queueDelete(app, record, key) {
  const local = { ...record, deleted_at: nowIso(), pending: true };
  const body = { revision: record.revision };
  return queue(app, { op: "delete", record_id: record.id, collection_id: record.collection_id, method: "DELETE", path: app.store.path(`/records/${record.id}`), body, key }, local, true);
}
