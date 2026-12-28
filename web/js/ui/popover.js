// A floating layer next to an anchor (menus, pickers): placed below, or above when there
// is more room there, never taller than the room it has; closed by Esc, by a click outside or when the anchor scrolls away. A layer
// opened from inside another (a select in the filter panel) sits on top of it: the outer
// one stays, a click in the inner one is not "outside", and Esc closes the top one first.

import { el } from "../core/dom.js";

const stack = [];

export function closeAll() {
  stack[0]?.close();
}

/** Is `target` inside the layer at `i` or a layer opened from it? */
const within = (i, target) => stack.slice(i).some((p) => p.node.contains(target));

/**
 * Show `content` next to `anchor`. Returns `{ node, close }`. `onClose` runs once.
 * `focusBack`: return focus to the anchor when closed by Esc.
 */
export function popover(anchor, content, { onClose, className = "", width } = {}) {
  // Keep the layers the anchor lies in; any other open layer goes.
  const parent = stack.findLastIndex((p) => p.node.contains(anchor));
  stack[parent + 1]?.close();
  const node = el("div", { class: `popover ${className}`.trim() }, content);
  // A modal dialog makes the rest of the page inert and sits above it: open inside it.
  const host = [...document.querySelectorAll("dialog[open]")].at(-1) ?? document.body;
  host.append(node);
  place(node, anchor, width);
  let closed = false;
  // Content filled in after opening (a select's list) needs placing again.
  const self = { node, close: () => close(), place: () => place(node, anchor, width) };
  const close = () => {
    if (closed) return;
    closed = true;
    // The layers opened from this one go with it.
    const i = stack.indexOf(self);
    if (i >= 0) stack.splice(i).slice(1).reverse().forEach((p) => p.close());
    node.remove();
    removeEventListener("pointerdown", outside, true);
    removeEventListener("keydown", esc, true);
    removeEventListener("resize", close);
    document.removeEventListener("scroll", onScroll, true);
    onClose?.();
  };
  const outside = (e) => {
    const i = stack.indexOf(self);
    if (!within(i, e.target) && !anchor.contains(e.target)) close();
  };
  const esc = (e) => {
    if (e.key !== "Escape" || stack.at(-1) !== self) return;
    // Not the dialog under the popover too.
    e.preventDefault();
    e.stopPropagation();
    close();
    anchor.focus?.();
  };
  const onScroll = (e) => {
    if (!within(stack.indexOf(self), e.target)) close();
  };
  addEventListener("pointerdown", outside, true);
  addEventListener("keydown", esc, true);
  addEventListener("resize", close);
  document.addEventListener("scroll", onScroll, true);
  stack.push(self);
  return self;
}

function place(node, anchor, width) {
  const r = anchor.getBoundingClientRect();
  if (width === "anchor") node.style.minWidth = `${r.width}px`;
  node.style.maxHeight = "";
  const h = node.offsetHeight;
  const w = node.offsetWidth;
  const roomBelow = innerHeight - r.bottom - 8;
  const roomAbove = r.top - 8;
  const below = h <= roomBelow || roomBelow >= roomAbove;
  node.style.maxHeight = `${Math.max(below ? roomBelow : roomAbove, 120)}px`;
  // Above, it hangs from the anchor's top, so a list shrinking as one types stays by it.
  node.style.top = below ? `${r.bottom + 4}px` : "";
  node.style.bottom = below ? "" : `${innerHeight - r.top + 4}px`;
  node.style.left = `${Math.max(4, Math.min(r.left, innerWidth - w - 4))}px`;
}
