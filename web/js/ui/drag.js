// Dragging with the pointer (docs/025), one module for the section tree, the page canvas,
// the tabs and the palette. Pointer events rather than the HTML drag API: the same for a
// mouse and a pen (a finger later), our own ghost and insertion marks, scrolling near the
// edges of what scrolls, Esc to cancel. Every drag has a keyboard way too, given by the
// screen that uses it.
//
//   draggable(handle, { start: () => payload | null, label: () => text, source, onEnd })
//   dropZone(node, { over(payload, x, y) → hint | null, leave(), drop(payload, hint) })
//
// A zone draws its own mark in `over` and takes it away in `leave`; `drop` gets the last
// hint. A payload is whatever the two sides agree on, such as `{ type: "section", id }`.

import { el } from "../core/dom.js";
import { edgeSpeed } from "./drag-geometry.js";

/** The pointer moves this far before a press becomes a drag, so clicks stay clicks. */
const THRESHOLD = 5;
const zones = new WeakMap();
let session = null;

/** Make `node` a place to drop onto; returns a function that stops it. */
export function dropZone(node, zone) {
  zones.set(node, zone);
  return () => zones.delete(node);
}

/** Is something being dragged now (a screen may hold back redrawing until it ends). */
export const dragging = () => Boolean(session?.started);

/** Let `handle` be pressed and dragged. Buttons and fields inside it keep their clicks. */
export function draggable(handle, opts) {
  handle.classList.add("is-draggable");
  handle.addEventListener("dragstart", (e) => e.preventDefault());
  handle.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || session) return;
    const inner = e.target.closest?.("button, input, select, textarea, [contenteditable], [data-no-drag]");
    if (inner && inner !== handle && handle.contains(inner)) return;
    begin(handle, opts, e);
  });
}

function begin(handle, opts, e) {
  session = { handle, opts, id: e.pointerId, x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, started: false, zone: null, hint: null };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
  window.addEventListener("pointercancel", cancel);
  window.addEventListener("keydown", key, true);
}

function move(e) {
  const s = session;
  if (!s || e.pointerId !== s.id) return;
  s.x = e.clientX;
  s.y = e.clientY;
  if (!s.started) {
    if (Math.hypot(s.x - s.x0, s.y - s.y0) < THRESHOLD) return;
    if (!start(s)) return end();
  }
  e.preventDefault();
  place(s);
  aim(s);
  scroll(s);
}

function start(s) {
  const payload = s.opts.start();
  if (!payload) return false;
  s.payload = payload;
  s.started = true;
  s.source = s.opts.source ?? s.handle;
  s.source.classList.add("is-drag-source");
  s.ghost = el("div", { class: "drag-ghost", "aria-hidden": "true" }, s.opts.label?.() ?? "");
  document.body.append(s.ghost);
  document.body.classList.add("is-dragging");
  window.getSelection()?.removeAllRanges();
  try {
    s.handle.setPointerCapture(s.id);
  } catch {
    // The handle may be gone already; the window still hears the pointer.
  }
  return true;
}

function place(s) {
  s.ghost.style.transform = `translate(${s.x + 14}px, ${s.y + 10}px)`;
}

/** The zone under the pointer and where in it the thing would land. */
function aim(s) {
  let node = document.elementFromPoint(s.x, s.y);
  let zone = null;
  while (node && !(zone = zones.get(node))) node = node.parentElement;
  if (s.zone && s.zone !== zone) s.zone.leave?.();
  s.zone = zone;
  s.hint = zone ? (zone.over(s.payload, s.x, s.y) ?? null) : null;
  if (!s.hint && zone) zone.leave?.();
  document.body.classList.toggle("is-drag-blocked", !s.hint);
}

/** Near an edge of what scrolls under the pointer, scroll it, and keep aiming. */
function scroll(s) {
  if (s.frame) return;
  const box = scroller(document.elementFromPoint(s.x, s.y));
  if (!box) return;
  const r = box.getBoundingClientRect();
  const dy = edgeSpeed(s.y, r.top, r.bottom);
  const dx = edgeSpeed(s.x, r.left, r.right);
  if (!dx && !dy) return;
  s.frame = requestAnimationFrame(() => {
    s.frame = 0;
    if (session !== s) return;
    box.scrollBy(dx, dy);
    aim(s);
    scroll(s);
  });
}

function scroller(node) {
  for (let n = node; n && n !== document.body; n = n.parentElement) {
    const style = getComputedStyle(n);
    const y = /(auto|scroll)/.test(style.overflowY) && n.scrollHeight > n.clientHeight;
    const x = /(auto|scroll)/.test(style.overflowX) && n.scrollWidth > n.clientWidth;
    if (x || y) return n;
  }
  return null;
}

function up(e) {
  const s = session;
  if (!s || e.pointerId !== s.id) return;
  if (!s.started) return end();
  // The click that follows the release would open what was dragged.
  const swallow = (c) => (c.preventDefault(), c.stopPropagation());
  window.addEventListener("click", swallow, { capture: true, once: true });
  setTimeout(() => window.removeEventListener("click", swallow, true), 0);
  const { zone, hint, payload } = s;
  zone?.leave?.();
  end();
  if (hint) zone.drop(payload, hint);
  s.opts.onEnd?.(Boolean(hint));
}

function cancel() {
  const s = session;
  if (!s) return;
  s.zone?.leave?.();
  end();
  if (s.started) s.opts.onEnd?.(false);
}

function key(e) {
  if (e.key !== "Escape" || !session?.started) return;
  e.preventDefault();
  e.stopPropagation();
  cancel();
}

function end() {
  const s = session;
  session = null;
  window.removeEventListener("pointermove", move);
  window.removeEventListener("pointerup", up);
  window.removeEventListener("pointercancel", cancel);
  window.removeEventListener("keydown", key, true);
  if (!s?.started) return;
  if (s.frame) cancelAnimationFrame(s.frame);
  s.ghost.remove();
  s.source.classList.remove("is-drag-source");
  document.body.classList.remove("is-dragging", "is-drag-blocked");
}
