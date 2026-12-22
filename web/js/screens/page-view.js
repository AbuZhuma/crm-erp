// A page of a section: its blocks one under another, each a view over a collection of the
// section with the block's settings over the view's own. The block a person last worked
// in is the active one: "N" makes a record there, and its form shows records of its
// collection in the panel. Widget blocks one after another share a grid of four columns,
// each as wide as its block says (docs/023).

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { CollectionView } from "./collection-view.js";
import { sortParam } from "./table-state.js";
import { WidgetBlock } from "./widget-block.js";

export class PageView {
  /** `onOpen(row, block)` and `onNew(block)`; a block is `{ n, collId, form }`. */
  constructor(app, page, { onOpen, onNew }) {
    this.app = app;
    this.page = page;
    this.id = page.id;
    this.blocks = [];
    this.widgets = [];
    this.active = null;
    this.node = el("div", { class: "page-blocks" });
    page.blocks.forEach((b, n) => (b.widget ? this.addWidget(b, n, onOpen, onNew) : this.add(b, n, onOpen, onNew)));
    this.node.classList.toggle("is-single", this.blocks.length === 1 && !this.widgets.length);
    if (!this.blocks.length && !this.widgets.length) fill(this.node, el("div", { class: "empty-state" }, el("h2", {}, t("page_empty")), el("p", { class: "text-muted" }, t("page_empty_text"))));
  }

  /** A block whose view or collection the person cannot see is left out quietly. */
  add(b, n, onOpen, onNew) {
    const { store } = this.app;
    const view = store.views.get(b.view);
    const coll = store.collections.get(b.collection);
    if (!view || !coll || !store.canCollection("records.read", coll.id)) return;
    const block = { n, collId: coll.id, form: b.form ?? null };
    const use = () => (this.active = block);
    block.view = new CollectionView(this.app, coll.id, {
      key: `block:${this.id}:${n}`,
      kind: view.view_kind,
      view: view.id,
      base: { columns: b.columns ?? view.columns, sort: sortParam(b.sort ?? view.sort) },
      fixed: b.filters ?? view.filters,
      badge: view.badge,
      first: `${this.id}:${n}`,
      onOpen: (row) => (use(), onOpen(row, block)),
      onNew: () => (use(), onNew(block)),
    });
    const head = el("header", { class: "page-block-head" }, el("h2", { class: "page-block-title" }, coll.name), el("span", { class: "text-muted" }, title(view.title)));
    this.node.append(el("section", { class: "page-block", onfocusin: use, onpointerdown: use }, head, block.view.node));
    this.blocks.push(block);
  }

  /** A widget; its records open in the panel like those of a table on the page. */
  addWidget(b, n, onOpen, onNew) {
    const pick = (collId) => (this.active = { n, collId, form: null });
    const w = new WidgetBlock(this.app, this.page, n, b, { onOpen: (row, collId) => (pick(collId), onOpen(row, this.active)), onNew: (collId, start) => (pick(collId), onNew(this.active, start)) });
    let grid = this.node.lastElementChild;
    if (!grid?.classList.contains("widget-grid")) this.node.append((grid = el("div", { class: "widget-grid" })));
    grid.append(w.node);
    this.widgets.push(w);
  }

  /** The block records of a collection are shown from: the active one if it fits. */
  blockFor(collId) {
    if (this.active?.collId === collId) return this.active;
    return this.blocks.find((b) => b.collId === collId) ?? null;
  }

  /** The form the panel shows records of a collection with. */
  formFor(collId) {
    return this.blockFor(collId)?.form ?? null;
  }

  markOpen(id) {
    for (const b of this.blocks) b.view.markOpen(id);
  }

  focus() {
    (this.active?.view ? this.active : this.blocks[0])?.view.focus();
  }

  destroy() {
    for (const b of this.blocks) b.view.destroy();
    for (const w of this.widgets) w.destroy();
  }
}
