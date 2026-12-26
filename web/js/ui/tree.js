// A tree of items (sections). Keyboard: Up/Down move, Right opens or goes in, Left closes
// or goes up, Enter opens. Rows are dragged by their handle (ui/drag.js): before or after
// another row, shown by a line at the level they would land on, or into it, shown by the
// future parent — never into itself or its own branch. A folded row held over opens.
// Other things may be dropped too (`accepts`, `onPlace`): a section template, say.
// `fits(payload, target, zone)` may refuse a place the server would refuse.
//
// `items`: flat `{ id, parent, label, href, heading }` in order; `open`: Set of expanded
// IDs. A heading has no page: its row only folds, and it is open until folded.

import { el } from "../core/dom.js";
import { draggable, dropZone } from "./drag.js";
import { treeZone } from "./drag-geometry.js";
import { icon } from "./icon.js";

/** How long a folded row is held over before it opens, ms. */
const OPEN_AFTER = 700;

export class Tree {
  constructor({ label, onMove, onPlace, accepts, fits, rowExtra, canDrag, openKey = "tree-open" }) {
    this.list = el("ul", { class: "tree", role: "tree", "aria-label": label });
    this.mark = el("div", { class: "tree-mark", hidden: true });
    this.node = el("div", { class: "tree-wrap" }, this.list, this.mark);
    this.onMove = onMove;
    this.onPlace = onPlace;
    this.accepts = accepts ?? ((p) => p.type === "tree");
    this.fits = fits ?? (() => true);
    this.rowExtra = rowExtra;
    this.canDrag = canDrag;
    this.openKey = openKey;
    this.saved = localStorage.getItem(openKey) !== null;
    this.open = new Set(JSON.parse(localStorage.getItem(openKey) || "[]"));
    this.shut = new Set(JSON.parse(localStorage.getItem(`${openKey}-shut`) || "[]"));
    this.hold = null;
    this.list.addEventListener("keydown", (e) => this.key(e));
    dropZone(this.node, {
      over: (p, x, y) => this.over(p, x, y),
      leave: () => this.clearDrop(true),
      drop: (p, hint) => this.dropped(p, hint),
    });
  }

  render(items, current) {
    this.items = items;
    this.byId = new Map(items.map((i) => [i.id, i]));
    this.current = current;
    const byParent = new Map();
    for (const it of items) {
      const k = it.parent ?? "";
      if (!byParent.has(k)) byParent.set(k, []);
      byParent.get(k).push(it);
    }
    // The way to the current item opens when it becomes current; folded later, it stays so.
    if (current !== this.openedFor && this.byId.has(current)) {
      this.openedFor = current;
      for (let p = this.byId.get(current)?.parent; p; p = this.byId.get(p)?.parent) this.setOpen(p, true);
    }
    const rows = [];
    const walk = (parent, depth) => {
      for (const it of byParent.get(parent) ?? []) {
        const kids = byParent.has(it.id);
        rows.push(this.row(it, depth, kids, it.id === current));
        if (kids && this.isOpen(it.id)) walk(it.id, depth + 1);
      }
    };
    walk("", 0);
    this.list.replaceChildren(...rows);
  }

  /** Every row with children open, unless the person has opened and closed rows here before. */
  openAll(items) {
    if (this.saved) return;
    for (const it of items) if (it.parent) this.open.add(it.parent);
  }

  isOpen(id) {
    return this.byId?.get(id)?.heading ? !this.shut.has(id) : this.open.has(id);
  }

  /** A heading remembers that it was folded, any other row that it was opened. */
  setOpen(id, open) {
    const heading = this.byId?.get(id)?.heading;
    const set = heading ? this.shut : this.open;
    if (open !== Boolean(heading)) set.add(id);
    else set.delete(id);
  }

  row(it, depth, kids, active) {
    const open = this.isOpen(it.id);
    const expanded = kids ? String(open) : undefined;
    const toggle = kids
      ? el("button", { type: "button", class: "tree-toggle", tabindex: "-1", "aria-hidden": "true", onclick: () => this.toggle(it.id) }, icon(open ? "chevron-down" : "chevron-right"))
      : el("span", { class: "tree-toggle" });
    const link = it.heading
      ? el("a", { class: "tree-label tree-heading", role: "button", tabindex: "-1", onclick: () => kids && this.toggle(it.id) }, it.label)
      : el("a", { class: `tree-label${active ? " is-active" : ""}`, href: it.href, tabindex: active ? "0" : "-1" }, it.label);
    const drag = this.canDrag?.(it);
    const li = el(
      "li",
      { class: `tree-row${it.heading ? " is-heading" : ""}`, role: "treeitem", "aria-expanded": expanded, "aria-current": active ? "page" : undefined, dataset: { id: it.id, depth: String(depth) } },
      drag ? icon("grip", "tree-grip") : null,
      toggle,
      link,
      this.rowExtra?.(it),
    );
    if (drag) draggable(li, { start: () => ({ type: "tree", id: it.id }), label: () => it.label });
    return li;
  }

  toggle(id) {
    this.setOpen(id, !this.isOpen(id));
    this.saveOpen();
    this.render(this.items, this.current);
  }

  key(e) {
    const links = [...this.list.querySelectorAll(".tree-label")];
    const i = links.indexOf(document.activeElement);
    if (i < 0) return;
    const li = links[i].closest("li");
    const id = li.dataset.id;
    const item = this.items.find((x) => x.id === id);
    const focus = (n) => {
      links.forEach((l) => (l.tabIndex = -1));
      n.tabIndex = 0;
      n.focus();
    };
    if (e.key === "ArrowDown" && links[i + 1]) focus(links[i + 1]);
    else if (e.key === "ArrowUp" && links[i - 1]) focus(links[i - 1]);
    else if (e.key === "ArrowRight" && li.getAttribute("aria-expanded") === "false") this.toggle(id);
    else if (e.key === "ArrowLeft" && li.getAttribute("aria-expanded") === "true") this.toggle(id);
    else if (e.key === "Enter" && item?.heading && li.hasAttribute("aria-expanded")) this.toggle(id);
    else if (e.key === "ArrowLeft" && item?.parent) {
      const up = this.list.querySelector(`li[data-id="${CSS.escape(item.parent)}"] .tree-label`);
      if (up) focus(up);
    } else return;
    e.preventDefault();
  }

  /** Where a dragged thing would go: next to the row under the pointer, or into it. */
  over(payload, x, y) {
    this.clearDrop(false);
    if (!this.accepts(payload)) return this.stopHold();
    const row = document.elementFromPoint(x, y)?.closest(".tree-row");
    const target = row?.dataset.id;
    if (!target || !this.list.contains(row)) return this.stopHold();
    if (payload.type === "tree" && this.within(target, payload.id)) {
      this.stopHold();
      return null;
    }
    const zone = treeZone(row.getBoundingClientRect(), y);
    if (!this.fits(payload, this.byId.get(target), zone)) return this.stopHold();
    if (zone === "inside") {
      row.dataset.drop = "inside";
      this.holdOver(row, target);
    } else {
      this.stopHold();
      this.showMark(row, zone);
    }
    return { target, zone };
  }

  /** The line where a row would land: at the target's level, after its open branch. */
  showMark(row, zone) {
    let edge = row;
    if (zone === "after") {
      const depth = Number(row.dataset.depth);
      for (let n = row.nextElementSibling; n && Number(n.dataset.depth) > depth; n = n.nextElementSibling) edge = n;
    }
    const box = this.node.getBoundingClientRect();
    const r = edge.getBoundingClientRect();
    const left = row.querySelector(".tree-toggle").getBoundingClientRect().left - box.left;
    this.mark.style.left = `${left}px`;
    this.mark.style.width = `${Math.max(24, box.width - left - 8)}px`;
    this.mark.style.top = `${(zone === "before" ? r.top : r.bottom) - box.top - 1}px`;
    this.mark.hidden = false;
  }

  /** A folded row held over opens, so its children can be reached. */
  holdOver(row, id) {
    if (row.getAttribute("aria-expanded") !== "false") return this.stopHold();
    if (this.hold?.id === id) return;
    this.stopHold();
    this.hold = { id, timer: setTimeout(() => ((this.hold = null), this.setOpen(id, true), this.saveOpen(), this.render(this.items, this.current)), OPEN_AFTER) };
  }

  stopHold() {
    if (this.hold) clearTimeout(this.hold.timer);
    this.hold = null;
    return null;
  }

  /** Dropped into a folded row: it opens, so what landed there stays in sight. */
  dropped(payload, { target, zone }) {
    this.stopHold();
    if (zone === "inside" && !this.isOpen(target)) {
      this.setOpen(target, true);
      this.saveOpen();
    }
    if (payload.type === "tree") this.onMove?.(payload.id, target, zone);
    else this.onPlace?.(payload, target, zone);
  }

  saveOpen() {
    this.saved = true;
    localStorage.setItem(this.openKey, JSON.stringify([...this.open]));
    localStorage.setItem(`${this.openKey}-shut`, JSON.stringify([...this.shut]));
  }

  /** Is `id` the item `root` or somewhere in its branch. */
  within(id, root) {
    for (let at = id; at; at = this.byId.get(at)?.parent) if (at === root) return true;
    return false;
  }

  clearDrop(left) {
    this.mark.hidden = true;
    this.list.querySelectorAll("[data-drop]").forEach((n) => delete n.dataset.drop);
    if (left) this.stopHold();
  }
}
