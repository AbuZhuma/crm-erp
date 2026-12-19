// The real-time connection of this tab (docs/019): one WebSocket that follows the open
// workspace. It remembers the last journal number it has; after a break it subscribes
// from there and the server sends what was missed. A message that does not start right
// after that number means something was lost: subscribe again from the number.
//
// State for the screens, as the store event "live": "online", "connecting", "offline".
// "rights" on the store: what the person may see changed (or may have, during a break),
// so lists are read again.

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
  /** `hooks`: `onGone()`, `onSignedOut()`, `onReset()`: what the app does then. */
  constructor(store, hooks) {
    this.store = store;
    this.hooks = hooks;
    this.seq = store.ws.last_seq;
    this.socket = null;
    this.tries = 0;
    this.state = "connecting";
    this.stopped = false;
    // Messages are put into the store one after another, never two at once.
    this.queue = Promise.resolve();
    window.addEventListener("online", () => this.connectSoon(0));
    window.addEventListener("offline", () => this.set("offline"));
  }

  start() {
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
        this.tries = 0;
        this.store.setMine(msg.mine);
        this.store.setLocks(msg.locks ?? []);
        this.set("online");
        // After a break, whose records are visible may have changed unseen.
        if (this.wasOnline) this.store.emit("rights");
        this.wasOnline = true;
        return;
      case "changes":
        if (!continues(this.seq, msg)) {
          // Late or lost: what this tab has is still right up to `seq`.
          if (msg.to > this.seq && !this.waiting) this.subscribe();
          return;
        }
        this.seq = msg.to;
        return apply(this.store, msg);
      case "lock":
        return this.store.noteLock(msg.lock, msg.held);
      case "rights":
        this.store.setMine(msg.mine);
        return this.store.emit("rights");
      case "reset":
        // Too much was missed to catch up: the screens read everything again.
        this.seq = msg.seq;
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
