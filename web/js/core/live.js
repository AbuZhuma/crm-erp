// The real-time connection of this tab (docs/019): one WebSocket that follows the open
// workspace. It remembers the last journal number it has; after a break it subscribes
// from there and the server sends what was missed. A message that does not start right
// after that number means something was lost: subscribe again from the number.
//
// State for the screens, as the store event "live": "online", "connecting", "offline".
// "rights" on the store: what the person may see changed (or may have, during a break),
// so lists are read again.
//
// Offline copies (docs/019) follow the same messages. When the copies on this device are
// older than the page, the subscription starts from the copies' number: what lies
// between goes to the copies only ("quiet"), the screens already have it from the page.
// Once online, changes waiting on the device are sent.

import { apply } from "./apply.js";

const PING_MS = 25_000;
/** Waits before trying again, in seconds; the last one repeats. */
const BACKOFF = [1, 2, 5, 10, 30];
/** Close code from the server: subscribe again at once. */
const RESUBSCRIBE = 4000;

/** Does a `changes` message continue from `seq`? Otherwise something was missed. */
export function continues(seq, msg) {
  return msg.from === seq + 1 && msg.to >= msg.from;
}

/** How long to wait before attempt `n` (0 is the first retry). */
export function backoff(n) {
  return BACKOFF[Math.min(n, BACKOFF.length - 1)] * 1000;
}

export class Live {
  /**
   * `hooks`: `onGone()`, `onSignedOut()`, `onReset()`, `onOnline()`: what the app does
   * then. `offline`: `{ copies, outbox }`, either may be null.
   */
  constructor(store, hooks, { copies = null, outbox = null } = {}) {
    this.store = store;
    this.hooks = hooks;
    this.copies = copies;
    this.outbox = outbox;
    this.seq = store.ws.last_seq;
    /** Up to this number changes are for the copies only. */
    this.quietUpTo = null;
    this.socket = null;
    this.tries = 0;
    this.state = "connecting";
    this.stopped = false;
    // Messages are put into the store one after another, never two at once.
    this.queue = Promise.resolve();
    window.addEventListener("online", () => this.connectSoon(0));
    window.addEventListener("offline", () => this.set("offline"));
  }

  async start() {
    const kept = this.copies ? (await this.copies.space().catch(() => null))?.seq ?? 0 : 0;
    if (kept > 0 && kept < this.seq) {
      this.quietUpTo = this.seq;
      this.seq = kept;
    }
    this.connect();
  }

  set(state) {
    if (this.state === state) return;
    this.state = state;
    this.store.emit("live", state);
  }

  connect() {
    if (this.stopped) return;
    clearTimeout(this.retry);
    this.set(navigator.onLine === false ? "offline" : "connecting");
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    const ws = new WebSocket(`${scheme}://${location.host}/api/v1/ws`);
    this.socket = ws;
    ws.onopen = () => {
      this.subscribe();
      this.ping = setInterval(() => this.send({ type: "ping" }), PING_MS);
    };
    ws.onmessage = (e) => this.received(e.data);
    ws.onclose = (e) => {
      clearInterval(this.ping);
      if (this.socket !== ws) return;
      this.socket = null;
      if (this.stopped) return;
      this.set(navigator.onLine === false ? "offline" : "connecting");
      this.connectSoon(e.code === RESUBSCRIBE ? 0 : backoff(this.tries++));
    };
  }

  connectSoon(ms) {
    if (this.stopped || this.socket) return;
    clearTimeout(this.retry);
    this.retry = setTimeout(() => this.connect(), ms);
  }

  send(msg) {
    if (this.socket?.readyState === WebSocket.OPEN) this.socket.send(JSON.stringify(msg));
  }

  /** Until `subscribed`, only the catch-up that starts right after `seq` is taken. */
  subscribe() {
    this.waiting = true;
    this.send({ type: "subscribe", workspace: this.store.ws.id, since: this.seq });
  }

  /** Changes for the screens: those after what the page already showed. */
  show(msg) {
    const quiet = this.quietUpTo;
    const items = quiet ? msg.items.filter((c) => c.seq > quiet) : msg.items;
    if (quiet && msg.to >= quiet) this.quietUpTo = null;
    if (items.length || msg.lost?.length) return apply(this.store, { ...msg, items });
  }

  /**
   * The copies are current up to `seq`. A `sight` other than the one they were made
   * with means they may hold records no longer the person's: fetch them again.
   */
  async keptUpTo({ seq, sight }) {
    if (!this.copies) return;
    try {
      const space = await this.copies.space();
      if (sight && space.sight && space.sight !== sight) this.copies.renew();
      await this.copies.setSpace({ ...(seq === undefined ? {} : { seq }), ...(sight ? { sight } : {}) });
    } catch (e) {
      console.warn("offline: copies", e);
    }
  }

  stop() {
    this.stopped = true;
    clearTimeout(this.retry);
    this.socket?.close();
  }

  received(text) {
    let msg;
    try {
      msg = JSON.parse(text);
    } catch {
      return;
    }
    this.queue = this.queue.then(() => this.handle(msg)).catch((e) => console.warn("live:", e));
  }

  async handle(msg) {
    switch (msg.type) {
      case "subscribed":
        this.waiting = false;
        this.seq = msg.seq;
        this.quietUpTo = null;
        this.tries = 0;
        this.store.setMine(msg.mine);
        this.store.setLocks(msg.locks ?? []);
        await this.keptUpTo({ seq: msg.seq, sight: msg.sight });
        this.set("online");
        // After a break, whose records are visible may have changed unseen.
        if (this.wasOnline) this.store.emit("rights");
        this.wasOnline = true;
        this.outbox?.flush();
        this.hooks.onOnline?.();
        return;
      case "changes":
        if (!continues(this.seq, msg)) {
          // Late or lost: what this tab has is still right up to `seq`.
          if (msg.to > this.seq && !this.waiting) this.subscribe();
          return;
        }
        this.seq = msg.to;
        await this.copies?.apply(msg).catch((e) => console.warn("offline: copies", e));
        return this.show(msg);
      case "lock":
        return this.store.noteLock(msg.lock, msg.held);
      case "stopwatch":
        return this.store.emit("stopwatch", msg);
      case "rights":
        this.store.setMine(msg.mine);
        await this.keptUpTo({ sight: msg.sight });
        return this.store.emit("rights");
      case "reset":
        if (this.quietUpTo) {
          // Only the copies were far behind: fetch them again, follow from the page's number.
          this.seq = this.quietUpTo;
          this.quietUpTo = null;
          this.copies?.renew();
          return this.subscribe();
        }
        // Too much was missed to catch up: the screens read everything again.
        this.seq = msg.seq;
        this.copies?.renew();
        this.subscribe();
        return this.hooks.onReset();
      case "gone":
        this.stop();
        return this.hooks.onGone();
      case "signed_out":
        this.stop();
        return this.hooks.onSignedOut();
      default:
        return;
    }
  }
}
