// Copies of tables on this device (docs/019): every table opened in the last 30 days,
// whole, up to 50 000 records; the rest is not kept. A copy is downloaded once in the
// background and then kept current by real-time changes, so without a connection the
// table still searches, sorts and filters (local-query.js).
//
// What a copy holds is exactly what the server sent this person: hidden fields are
// already cut, records of owners they do not see never come. When what they may see
// changes, the copies of that workspace are downloaded again.

import * as api from "../core/api.js";
import { plan, run } from "./local-query.js";

export const KEEP_DAYS = 30;
export const MAX_RECORDS = 50_000;
const PAGE = 500;
const DAY = 86_400_000;

/** Is a table opened at `openedAt` still kept at `now`? */
export function kept(openedAt, now) {
  return now - openedAt < KEEP_DAYS * DAY;
}

/** Should the copy take `row` over what it has? Own unsent changes stay until sent. */
export function newer(have, row) {
  return !have || (!have.pending && have.revision <= row.revision);
}

export class Copies {
  constructor(store, db) {
    this.store = store;
    this.db = db;
    /** Collections downloading now, so each is fetched once. */
    this.loading = new Map();
    /** Per download: records that came in real time meanwhile, kept even if unlisted. */
    this.touched = new Map();
  }

  get ws() {
    return this.store.ws.id;
  }

  /** Up to which journal number this workspace's copies are current (0: none yet). */
  async seq() {
    return (await this.db.get("spaces", this.ws))?.seq ?? 0;
  }

  async space() {
    return (await this.db.get("spaces", this.ws)) ?? { id: this.ws, seq: 0, access: null };
  }

  async setSpace(patch) {
    await this.db.put("spaces", { ...(await this.space()), ...patch });
  }

  /** The table was opened: keep it, and fetch it if the copy is not whole. */
  async keep(collId) {
    const t = (await this.db.get("tables", collId)) ?? { id: collId, ws: this.ws, complete: false };
    await this.db.put("tables", { ...t, opened_at: Date.now() });
    if (!t.complete && !t.too_big) this.download(collId);
  }

  download(collId) {
    if (!this.loading.has(collId)) {
      this.touched.set(collId, new Set());
      const job = this.fetchAll(collId)
        .catch((e) => console.warn("offline: copy not downloaded", collId, e.code ?? e))
        .finally(() => (this.loading.delete(collId), this.touched.delete(collId)));
      this.loading.set(collId, job);
    }
    return this.loading.get(collId);
  }

  async fetchAll(collId) {
    const path = this.store.path(`/collections/${collId}/records`);
    const head = await api.get(path, [["limit", "1"], ["count", "true"]]);
    const t = await this.db.get("tables", collId);
    if (!t) return;
    if (head.count > MAX_RECORDS) return this.db.put("tables", { ...t, too_big: true, complete: false });
    // Changes during the download come in real time and are put in as well; the newer
    // revision wins either way, so the order does not matter.
    const seen = new Set();
    let cursor = null;
    do {
      const params = [["limit", String(PAGE)]];
      if (cursor) params.push(["cursor", cursor]);
      const page = await api.get(path, params);
      await this.putRows(page.items);
      page.items.forEach((r) => seen.add(r.id));
      cursor = page.next_cursor;
    } while (cursor);
    await this.dropUnseen(collId, seen);
    const now = await this.db.get("tables", collId);
    if (now) await this.db.put("tables", { ...now, complete: true, too_big: false, count: seen.size });
  }

  /** Records the server no longer lists for this person (deleted or out of sight). */
  async dropUnseen(collId, seen) {
    const touched = this.touched.get(collId) ?? new Set();
    const have = await this.db.byIndex("records", "coll", collId);
    for (const r of have) if (!seen.has(r.id) && !touched.has(r.id) && !r.pending && !r.deleted_at) await this.db.del("records", r.id);
  }

  /** Put rows that are newer than the copy's. Rows of tables not kept are left out. */
  async putRows(rows, onlyKept = false) {
    if (!rows.length) return;
    const tables = onlyKept ? new Set((await this.db.all("tables")).map((t) => t.id)) : null;
    const todo = tables ? rows.filter((r) => tables.has(r.collection_id)) : rows;
    await this.db.run("records", "readwrite", (s) =>
      Promise.all(
        todo.map(
          (row) =>
            new Promise((resolve, reject) => {
              const get = s.records.get(row.id);
              get.onsuccess = () => {
                if (newer(get.result, row)) s.records.put(row);
                resolve();
              };
              get.onerror = () => reject(get.error);
            }),
        ),
      ),
    );
  }

  /** A record the server just answered with, for kept tables. Errors are not the caller's. */
  note(record) {
    this.putRows([record], true).catch((e) => console.warn("offline: copies", e));
  }

  /** A record exactly as given: an own change, sent or not. */
  putOwn(record) {
    return this.db.put("records", record);
  }

  get(id) {
    return this.db.get("records", id);
  }

  remove(id) {
    return this.db.del("records", id);
  }

  /** A real-time `changes` message: rows and records out of sight. */
  async apply(msg) {
    const rows = Object.values(msg.records ?? {});
    for (const r of rows) this.touched.get(r.collection_id)?.add(r.id);
    await this.putRows(rows, true);
    for (const id of msg.lost ?? []) await this.remove(id);
    await this.setSpace({ seq: msg.to });
  }

  /**
   * Rows of a kept, whole copy for list parameters, or null if the copy cannot answer
   * (not kept, not downloaded yet, or parameters it does not understand).
   */
  async query(collId, params, fields, me, today) {
    const t = await this.db.get("tables", collId);
    const p = plan(params, fields, me, today);
    if (!t?.complete || !p) return null;
    return run(p, await this.db.byIndex("records", "coll", collId));
  }

  /** What the person may see changed: download this workspace's copies again. */
  async renew() {
    const tables = (await this.db.all("tables")).filter((t) => t.ws === this.ws);
    for (const t of tables) {
      await this.db.put("tables", { ...t, complete: false, too_big: false });
      this.download(t.id);
    }
  }

  /** Drop tables not opened for 30 days. */
  async sweep(now = Date.now()) {
    for (const t of await this.db.all("tables")) {
      if (kept(t.opened_at ?? 0, now)) continue;
      await this.db.delByIndex("records", "coll", t.id);
      await this.db.del("tables", t.id);
    }
  }
}
