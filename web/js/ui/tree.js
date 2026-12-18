// A tree of items (sections). Keyboard: Up/Down move, Right opens or goes in, Left closes
// or goes up, Enter opens. Rows can be dragged: before or after another row, or into it.
//
// `items`: flat `{ id, parent, label, href }` in order; `open`: Set of expanded IDs.

import { el } from "../core/dom.js";

export class Tree {
  constructor({ label, onMove, rowExtra, canDrag }) {
    this.node = el("ul", { class: "tree", role: "tree", "aria-label": label });
    this.onMove = onMove;
    this.rowExtra = rowExtra;
    this.canDrag = canDrag;
    this.open = new Set(JSON.parse(localStorage.getItem("tree-open") || "[]"));
    this.node.addEventListener("keydown", (e) => this.key(e));
  }

  render(items, current) {
    this.items = items;
    const byParent = new Map();
    for (const it of items) {
      const k = it.parent ?? "";
      if (!byParent.has(k)) byParent.set(k, []);
      byParent.get(k).push(it);
    }
    // The way to the current item is always open.
    for (let p = items.find((i) => i.id === current)?.parent; p; p = items.find((i) => i.id === p)?.parent) this.open.add(p);
    const rows = [];
    const walk = (parent, depth) => {
      for (const it of byParent.get(parent) ?? []) {
        const kids = byParent.has(it.id);
        rows.push(this.row(it, depth, kids, it.id === current));
        if (kids && this.open.has(it.id)) walk(it.id, depth + 1);
      }
    };
    walk("", 0);
    this.node.replaceChildren(...rows);
  }

  row(it, depth, kids, active) {
    const expanded = kids ? String(this.open.has(it.id)) : undefined;
    const toggle = kids
      ? el("button", { type: "button", class: "tree-toggle", tabindex: "-1", "aria-hidden": "true", onclick: () => this.toggle(it.id) }, this.open.has(it.id) ? "▾" : "▸")
      : el("span", { class: "tree-toggle" });
    const link = el("a", { class: `tree-label${active ? " is-active" : ""}`, href: it.href, tabindex: active ? "0" : "-1" }, it.label);
    const li = el(
      "li",
      { class: "tree-row", role: "treeitem", "aria-expanded": expanded, "aria-current": active ? "page" : undefined, dataset: { id: it.id, depth: String(depth) } },
      toggle,
      link,
      this.rowExtra?.(it),
    );
    if (this.canDrag?.(it)) this.draggable(li, it);
    return li;
  }

  toggle(id) {
    if (this.open.has(id)) this.open.delete(id);
    else this.open.add(id);
    localStorage.setItem("tree-open", JSON.stringify([...this.open]));
    this.render(this.items, this.node.querySelector(".tree-label.is-active")?.closest("li").dataset.id);
  }

  key(e) {
    const links = [...this.node.querySelectorAll(".tree-label")];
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
    else if (e.key === "ArrowLeft" && item?.parent) {
      const up = this.node.querySelector(`li[data-id="${CSS.escape(item.parent)}"] .tree-label`);
      if (up) focus(up);
    } else return;
    e.preventDefault();
  }

  /* Drag and drop: the upper quarter of a row drops before it, the lower quarter after
     it, the middle into it. */
  draggable(li, it) {
    li.draggable = true;
    li.addEventListener("dragstart", (e) => {
      e.dataTransfer.setData("text/x-tree", it.id);
      e.dataTransfer.effectAllowed = "move";
      li.classList.add("is-dragging");
    });
    li.addEventListener("dragend", () => {
      li.classList.remove("is-dragging");
      this.clearDrop();
    });
    li.addEventListener("dragover", (e) => {
      if (!e.dataTransfer.types.includes("text/x-tree")) return;
      e.preventDefault();
      this.clearDrop();
      li.dataset.drop = this.zone(li, e);
    });
    li.addEventListener("dragleave", () => delete li.dataset.drop);
    li.addEventListener("drop", (e) => {
      e.preventDefault();
      const moved = e.dataTransfer.getData("text/x-tree");
      const zone = this.zone(li, e);
      this.clearDrop();
      if (moved && moved !== it.id) this.onMove?.(moved, it.id, zone);
    });
  }

  zone(li, e) {
    const r = li.getBoundingClientRect();
    const y = (e.clientY - r.top) / r.height;
    return y < 0.25 ? "before" : y > 0.75 ? "after" : "inside";
  }

  clearDrop() {
    this.node.querySelectorAll("[data-drop]").forEach((n) => delete n.dataset.drop);
  }
}
