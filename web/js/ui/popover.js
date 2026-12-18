// A floating layer next to an anchor (menus, pickers): placed below, or above when there
// is no room; closed by Esc, by a click outside or when the anchor scrolls away.

import { el } from "../core/dom.js";

let open = null;

export function closeAll() {
  open?.close();
}

/**
 * Show `content` next to `anchor`. Returns `{ node, close }`. `onClose` runs once.
 * `focusBack`: return focus to the anchor when closed by Esc.
 */
export function popover(anchor, content, { onClose, className = "", width } = {}) {
  closeAll();
  const node = el("div", { class: `popover ${className}`.trim() }, content);
  // A modal dialog makes the rest of the page inert and sits above it: open inside it.
  const host = [...document.querySelectorAll("dialog[open]")].at(-1) ?? document.body;
  host.append(node);
  place(node, anchor, width);
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    node.remove();
    removeEventListener("pointerdown", outside, true);
    removeEventListener("keydown", esc, true);
    removeEventListener("resize", close);
    document.removeEventListener("scroll", onScroll, true);
    if (open?.node === node) open = null;
    onClose?.();
  };
  const outside = (e) => {
    if (!node.contains(e.target) && !anchor.contains(e.target)) close();
  };
  const esc = (e) => {
    if (e.key === "Escape") {
      // Not the dialog under the popover too.
      e.preventDefault();
      e.stopPropagation();
      close();
      anchor.focus?.();
    }
  };
  const onScroll = (e) => {
    if (!node.contains(e.target)) close();
  };
  addEventListener("pointerdown", outside, true);
  addEventListener("keydown", esc, true);
  addEventListener("resize", close);
  document.addEventListener("scroll", onScroll, true);
  open = { node, close };
  return open;
}

function place(node, anchor, width) {
  const r = anchor.getBoundingClientRect();
  if (width === "anchor") node.style.minWidth = `${r.width}px`;
  const h = node.offsetHeight;
  const w = node.offsetWidth;
  const below = r.bottom + 4 + h <= innerHeight || r.top < h;
  const top = below ? r.bottom + 4 : r.top - 4 - h;
  const left = Math.max(4, Math.min(r.left, innerWidth - w - 4));
  node.style.top = `${Math.max(4, top)}px`;
  node.style.left = `${left}px`;
}
