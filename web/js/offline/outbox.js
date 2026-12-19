// Own changes to records made without a connection (docs/019). They wait on the device
// in the order they were made and go out when the connection is back, each with the
// key it was given, so a change that did reach the server before is not made twice.
//
// What the answer means for the change (`outcome`):
// - done: applied; later changes of the same record now start from the new revision;
// - conflict: someone changed the record meanwhile; the person chooses per field;
// - locked: someone is editing it; it waits until they let go, or is cancelled;
// - rejected: no right any more, gone, or not valid now; kept with the reason so the
//   input can be copied, the record shows the server's state again;
// - retry: no connection or the server is busy; sending stops and resumes later.
// Changes of a record wait behind one of its changes that is not settled.
//
// Store: `pending` (IDs of records with changes not sent) and the event "outbox".

import * as api from "../core/api.js";

/** What an answer means for a queued change. */
export function outcome(status, code) {
  if (status >= 200 && status < 300) return "done";
  if (status === 0 || status === 408 || status === 429 || status >= 500) return "retry";
  if (status === 401) return "retry";
  if (status === 409 && code === "revision_conflict") return "conflict";
  if (status === 423) return "locked";
  return "rejected";
}

/** Which changes to send now, in order: queued ones not behind an unsettled one. */
export function sendable(items) {
  const blocked = new Set();
  const out = [];
  for (const it of items) {
    if (it.state !== "queued") blocked.add(it.record_id);
    else if (!blocked.has(it.record_id)) out.push(it);
  }
  return out;
}

export class Outbox {
  constructor(store, db, copies) {
    this.store = store;
    this.db = db;
    this.copies = copies;
    this.items = [];
    this.sending = false;
    this.again = false;
    // Someone let go of a record: what waited for it goes again.
    store.on("locks", () => this.unlocked());
  }

  async load() {
    const all = await this.db.byIndex("outbox", "ws", this.store.ws.id);
    this.items = all.sort((a, b) => a.n - b.n);
    this.changed();
  }

  changed() {
    this.store.pending = new Set(this.items.map((i) => i.record_id));
    this.store.emit("outbox", this.items);
  }

  get count() {
    return this.items.length;
  }

  has(recordId) {
    return this.items.some((i) => i.record_id === recordId);
  }

  /** Queue a change: `{ op, record_id, collection_id, method, path, body, key }`. */
  async add(change) {
    const item = { ...change, ws: this.store.ws.id, state: "queued", at: Date.now() };
    item.n = await this.db.put("outbox", item);
    this.items.push(item);
    this.changed();
    return item;
  }

  async save(item) {
    await this.db.put("outbox", item);
    this.changed();
  }

  async drop(item) {
    this.items = this.items.filter((i) => i !== item);
    await this.db.del("outbox", item.n);
    this.changed();
  }

  /** Send what can go, one at a time. Safe to call any time; runs once at a time. */
  async flush() {
    if (this.sending) return void (this.again = true);
    this.sending = true;
    try {
      let next;
      while ((next = sendable(this.items)[0])) {
        if ((await this.send(next)) === "retry") break;
      }
    } finally {
      this.sending = false;
      if (this.again) {
        this.again = false;
        this.flush();
      }
    }
  }

  async send(item) {
    let result = null;
    let error = null;
    try {
      result = await api.command(item.method, item.path, item.body, item.key);
    } catch (e) {
      error = e;
    }
    const what = outcome(error ? error.status : 200, error?.code);
    if (what === "done") await this.done(item, result);
    else if (what === "conflict") await this.save(Object.assign(item, { state: "conflict" }));
    else if (what === "locked") await this.save(Object.assign(item, { state: "locked", lock: error.details?.lock ?? null }));
    else if (what === "rejected") {
      await this.save(Object.assign(item, { state: "rejected", reason: { code: error.code, message: error.message, field: error.field } }));
      await this.restore(item);
    }
    return what;
  }

  /** Applied: the record as the server has it, unless more own changes still wait. */
  async done(item, record) {
    await this.drop(item);
    const later = this.items.filter((i) => i.record_id === item.record_id);
    for (const i of later) {
      if (i.body?.revision !== undefined) {
        i.body = { ...i.body, revision: record.revision };
        await this.db.put("outbox", i);
      }
    }
    let shown = record;
    if (later.length) {
      const local = await this.copies.get(item.record_id);
      shown = { ...(local ?? record), revision: record.revision, pending: true };
    }
    await this.copies.putOwn(shown);
    this.store.emit("record", shown, { own: true });
  }

  /** Back to the server's state of a record whose own change did not go through. */
  async restore(item) {
    if (item.op === "create") {
      await this.copies.remove(item.record_id);
      return this.store.emit("record-gone", { id: item.record_id, collection_id: item.collection_id });
    }
    try {
      const fresh = await api.get(this.store.path(`/records/${item.record_id}`));
      await this.copies.putOwn(fresh);
      this.store.emit("record", fresh, { own: true });
    } catch (e) {
      if (e.status !== 404) return;
      await this.copies.remove(item.record_id);
      this.store.emit("record-gone", { id: item.record_id, collection_id: item.collection_id });
    }
  }

  /** The person settled a conflict: `change` is what to put on top of `fresh`, or null. */
  async settle(item, fresh, change) {
    if (!change) {
      await this.drop(item);
      await this.copies.putOwn(fresh);
      this.store.emit("record", fresh, { own: true });
      return this.flush();
    }
    // A new command: the old key belongs to the answer "conflict".
    Object.assign(item, { state: "queued", key: crypto.randomUUID(), body: { ...change, revision: fresh.revision } });
    await this.save(item);
    return this.flush();
  }

  /** The person gave up a change: it is dropped and the record shows the server's state. */
  async cancel(item) {
    await this.drop(item);
    if (!this.has(item.record_id)) await this.restore(item);
    this.flush();
  }

  unlocked() {
    let any = false;
    for (const i of this.items) {
      if (i.state === "locked" && !this.store.lockedByOther("record", i.record_id)) {
        i.state = "queued";
        any = true;
      }
    }
    if (any) this.flush();
  }
}
