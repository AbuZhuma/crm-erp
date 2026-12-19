// IndexedDB of one person on this device (docs/019): `crm-<abuzhuma ID>`, so after a
// sign-in as someone else nothing of the previous person is read. Signing out wipes
// every such database (the service worker does it, see sw.js).
//
// Stores:
// - `records`: copies of records, as the server sent them; `pending` marks an own
//   change not sent yet. Index `coll` on `collection_id`.
// - `tables`: which collections are kept on the device and whether the copy is whole.
// - `spaces`: per workspace, up to which journal number the copies are current.
// - `outbox`: own changes made without a connection, in the order they were made.

const VERSION = 1;
export const PREFIX = "crm-";

const req = (r) =>
  new Promise((resolve, reject) => {
    r.onsuccess = () => resolve(r.result);
    r.onerror = () => reject(r.error);
  });

function upgrade(db) {
  const records = db.createObjectStore("records", { keyPath: "id" });
  records.createIndex("coll", "collection_id");
  db.createObjectStore("tables", { keyPath: "id" });
  db.createObjectStore("spaces", { keyPath: "id" });
  const outbox = db.createObjectStore("outbox", { keyPath: "n", autoIncrement: true });
  outbox.createIndex("ws", "ws");
}

export class Idb {
  constructor(db) {
    this.db = db;
  }

  /** The database of `userId`, or null where IndexedDB is not available. */
  static async open(userId) {
    if (typeof indexedDB === "undefined") return null;
    const r = indexedDB.open(PREFIX + userId, VERSION);
    r.onupgradeneeded = () => upgrade(r.result);
    try {
      const db = await req(r);
      // Another tab with a newer version wants to upgrade: let it.
      db.onversionchange = () => db.close();
      return new Idb(db);
    } catch (e) {
      console.warn("offline: no local database", e);
      return null;
    }
  }

  /** Run `fn(stores)` in one transaction; resolves to what `fn` returned when it commits. */
  run(names, mode, fn) {
    return new Promise((resolve, reject) => {
      const tx = this.db.transaction(names, mode);
      const stores = Object.fromEntries([names].flat().map((n) => [n, tx.objectStore(n)]));
      let out;
      tx.oncomplete = () => resolve(out);
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
      Promise.resolve(fn(stores)).then((v) => (out = v), reject);
    });
  }

  get(name, key) {
    return this.run(name, "readonly", (s) => req(s[name].get(key)));
  }

  all(name) {
    return this.run(name, "readonly", (s) => req(s[name].getAll()));
  }

  byIndex(name, index, key) {
    return this.run(name, "readonly", (s) => req(s[name].index(index).getAll(key)));
  }

  put(name, value) {
    return this.run(name, "readwrite", (s) => req(s[name].put(value)));
  }

  del(name, key) {
    return this.run(name, "readwrite", (s) => req(s[name].delete(key)));
  }

  /** Delete every entry of `index` = `key` (all records of one collection). */
  delByIndex(name, index, key) {
    return this.run(name, "readwrite", (s) => req(s[name].index(index).getAllKeys(key)).then((keys) => Promise.all(keys.map((k) => req(s[name].delete(k))))));
  }
}
