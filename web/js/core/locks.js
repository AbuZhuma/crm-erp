// Edit locks this tab holds (docs/019): taken when editing starts, renewed every 10 s
// while the person works in the object, released when they save or leave, and let go
// on their own after 5 minutes without input. Locks of others come in real time and
// live in the store (`store.locks`, event "locks").
//
// Store event "lock-lost": a lock of ours ended without us (broken, or it ran out).

import * as api from "./api.js";

export const RENEW_MS = 10_000;
export const IDLE_MS = 5 * 60_000;

const key = (entity, id) => `${entity}:${id}`;

/** Is a lock of ours idle long enough to be let go? */
export function idle(lastInput, now) {
  return now - lastInput >= IDLE_MS;
}

export class Locks {
  constructor(store) {
    this.store = store;
    /** Ours: `entity:id` → `{ lock, input }` (time of the last input). */
    this.held = new Map();
    this.timer = setInterval(() => this.renewAll(), RENEW_MS);
    store.on("locks", (e) => e && !e.held && this.ended(e.lock));
  }

  holds(entity, id) {
    return this.held.has(key(entity, id));
  }

  /**
   * Take the lock, or renew ours. Resolves to `{ ok: true }`, or `{ ok: false, lock }`
   * when someone else holds it; other refusals are thrown.
   */
  async take(entity, id) {
    try {
      const lock = await api.post(this.store.path("/locks"), { entity, id });
      this.held.set(key(entity, id), { lock, input: Date.now() });
      this.store.locks.set(key(entity, id), lock);
      return { ok: true };
    } catch (e) {
      if (e.code === "locked" && e.details?.lock) {
        this.store.noteLock(e.details.lock, true);
        return { ok: false, lock: e.details.lock };
      }
      throw e;
    }
  }

  /** The person typed or picked something in the object. */
  touch(entity, id) {
    const h = this.held.get(key(entity, id));
    if (h) h.input = Date.now();
  }

  async release(entity, id) {
    const k = key(entity, id);
    const h = this.held.get(k);
    if (!h) return;
    this.held.delete(k);
    if (this.store.locks.get(k)?.id === h.lock.id) this.store.locks.delete(k);
    try {
      await api.del(this.store.path(`/locks/${h.lock.id}`));
    } catch {
      // Gone already: it runs out by itself anyway.
    }
  }

  /** Break someone else's lock (the screen asked first). */
  async breakLock(lock) {
    await api.del(this.store.path(`/locks/${lock.id}`));
    this.store.noteLock(lock, false);
  }

  /** The page goes away: let go of everything, even if the answer is never read. */
  leaveAll() {
    for (const h of this.held.values()) {
      fetch(`/api/v1${this.store.path(`/locks/${h.lock.id}`)}`, { method: "DELETE", credentials: "same-origin", keepalive: true }).catch(() => {});
    }
    this.held.clear();
  }

  async renewAll() {
    const now = Date.now();
    for (const [k, h] of [...this.held]) {
      const [entity, id] = k.split(":");
      if (idle(h.input, now)) {
        await this.release(entity, id);
        continue;
      }
      try {
        h.lock = await api.post(this.store.path(`/locks/${h.lock.id}/renew`), {});
      } catch (e) {
        if (e.status === 404) this.lost(k, h.lock);
      }
    }
  }

  /** The server says a lock ended: if it was ours and we did not let it go, tell. */
  ended(lock) {
    const k = key(lock.entity, lock.entity_id);
    if (this.held.get(k)?.lock.id === lock.id) this.lost(k, lock);
  }

  lost(k, lock) {
    this.held.delete(k);
    this.store.emit("lock-lost", lock);
  }
}
