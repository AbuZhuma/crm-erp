// A page of a section: its blocks one under another, each a view over a collection of the
// section with the block's settings over the view's own. The block a person last worked
// in is the active one: "N" makes a record there, and its form shows records of its
// collection in the panel. Widget blocks one after another share a grid of four columns,
// each as wide as its block says (docs/023). Over them, the range of days they show
// (docs/027), loaded with its module only on a page that counts something.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { CollectionView } from "./collection-view.js";
import { sortParam } from "./table-state.js";
import { WidgetBlock } from "./widget-block.js";
import { FormBlock } from "./form-block.js";
import { formOf, isWidget, viewOf, widgetOf } from "../core/blocks.js";

/**
 * The block's heading: the table, with its section when it is another's (a notebook,
 * docs/091), and the view's name only when it says more than the table's: not «Темы Темы».
 */
function blockHead(view, coll, store = null, sectionId = null) {
  const viewName = title(view.title);
  const other = store && coll.section_id !== sectionId ? store.sections.get(coll.section_id)?.name : null;
  return el("header", { class: "page-block-head" }, el("h2", { class: "page-block-title" }, other ? `${coll.name} · ${other}` : coll.name), viewName && viewName !== coll.name ? el("span", { class: "text-muted" }, viewName) : null);
}

export class PageView {
  /** `onOpen(row, block, field)` and `onNew(block)`; a block is `{ n, collId, form }`. */
  constructor(app, page, { onOpen, onNew }) {
    this.app = app;
    this.page = page;
    this.id = page.id;
    this.blocks = [];
    this.widgets = [];
    this.forms = [];
    this.notebooks = [];
    this.active = null;
    this.node = el("div", { class: "page-blocks" });
    this.range = null;
    const counts = page.blocks.some((b) => isWidget(b) && countsDays(widgetOf(app.store, b)));
    this.ranged = counts ? this.rangeBar() : null;
    page.blocks.forEach((b, n) => (isWidget(b) ? this.addWidget(b, n, onOpen, onNew) : this.add(b, n, onOpen, onNew)));
    this.node.classList.toggle("is-single", this.blocks.length === 1 && !this.widgets.length && !this.forms.length && !this.notebooks.length);
    if (!this.blocks.length && !this.widgets.length && !this.forms.length && !this.notebooks.length) fill(this.node, el("div", { class: "empty-state" }, el("h2", {}, t("page_empty")), el("p", { class: "text-muted" }, t("page_empty_text"))));
  }

  /** A block whose view or collection the person cannot see is left out quietly. */
  add(b, n, onOpen, onNew) {
    const { store } = this.app;
    const view = viewOf(store, b);
    const coll = store.collections.get(b.collection);
    if (!view || !coll || !store.canCollection("records.read", coll.id)) return;
    if (view.view_kind === "core.form") return this.addForm(b, view, coll);
    if (view.view_kind === "core.notebook") return this.addNotebook(b, n, view, coll, onNew);
    const block = { n, collId: coll.id, form: formOf(b) };
    const use = () => (this.active = block);
    block.view = new CollectionView(this.app, coll.id, {
      key: `block:${this.id}:${n}`,
      kind: view.view_kind,
      base: { columns: b.columns ?? view.columns, sort: sortParam(b.sort ?? view.sort) },
      fixed: b.filters ?? view.filters,
      badge: view.badge,
      exportFormat: view.export,
      first: `${this.id}:${n}`,
      onOpen: (row, field) => (use(), onOpen(row, block, field)),
      onNew: () => (use(), onNew(block)),
    });
    this.node.append(el("section", { class: "page-block", onfocusin: use, onpointerdown: use }, blockHead(view, coll), block.view.node));
    this.blocks.push(block);
  }

  /** A form for new records (docs/056), for those who may make them. */
  addForm(b, view, coll) {
    if (this.app.store.archived || !this.app.store.canCollection("records.create", coll.id)) return;
    const form = new FormBlock(this.app, coll.id, formOf(b));
    this.node.append(el("section", { class: "page-block page-block-form" }, blockHead(view, coll), form.node));
    this.forms.push(form);
  }

  /**
   * A notebook (docs/091), its module loaded with it. An open part takes the page: the
   * other blocks step aside until it is closed.
   */
  addNotebook(b, n, view, coll, onNew) {
    const section = el("section", { class: "page-block page-block-notebook" }, blockHead(view, coll, this.app.store, this.page.section_id));
    const holder = { collId: coll.id, form: formOf(b), block: null };
    this.node.append(section);
    this.notebooks.push(holder);
    import("./notebook-view/index.js").then(({ NotebookBlock }) => {
      if (this.gone) return;
      holder.block = new NotebookBlock(this.app, b, n, view, {
        onNew: (start) => onNew({ n, collId: coll.id, form: formOf(b) }, start),
        onOpen: (open) => {
          section.classList.toggle("is-open", open);
          this.node.classList.toggle("is-reading", this.node.querySelector(".page-block-notebook.is-open") !== null);
        },
      });
      section.append(holder.block.node);
      holder.block.update(new URLSearchParams(location.search));
    });
  }

  /** The address changed: a notebook may open or close a part. */
  update(query) {
    for (const nb of this.notebooks) nb.block?.update(query);
  }

  /** A widget; its records open in the panel like those of a table on the page. */
  addWidget(b, n, onOpen, onNew) {
    const pick = (collId) => (this.active = { n, collId, form: null });
    const w = new WidgetBlock(this.app, this.page, n, b, {
      onOpen: (row, collId) => (pick(collId), onOpen(row, this.active)),
      onNew: (collId, start) => (pick(collId), onNew(this.active, start)),
      range: () => this.range,
      ranged: this.ranged,
    });
    let grid = this.node.lastElementChild;
    if (!grid?.classList.contains("widget-grid")) this.node.append((grid = el("div", { class: "widget-grid" })));
    grid.append(w.node);
    this.widgets.push(w);
  }

  /** The range bar at the top; widgets ask again when it changes. */
  async rangeBar() {
    try {
      const { RangeBar } = await import("./range-bar.js");
      const save = async () => {
        const { save: saveFile } = await import("../core/download.js");
        saveFile(this.app.store.path(`/pages/${this.page.id}/export`), { params: this.range?.params ?? [], fallback: "page.xlsx" });
      };
      const bar = new RangeBar(
        this.app,
        this.page.id,
        (range) => {
          this.range = range;
          for (const w of this.widgets) w.view.reload();
        },
        save,
      );
      this.range = bar.range;
      this.node.prepend(bar.node);
    } catch {
      // Without the bar the widgets show their own ranges.
    }
  }

  /** The block records of a collection are shown from: the active one if it fits. */
  blockFor(collId) {
    if (this.active?.collId === collId) return this.active;
    return this.blocks.find((b) => b.collId === collId) ?? null;
  }

  /** The form the panel shows records of a collection with. */
  formFor(collId) {
    return this.blockFor(collId)?.form ?? this.notebooks.find((nb) => nb.collId === collId)?.form ?? null;
  }

  markOpen(id) {
    for (const b of this.blocks) b.view.markOpen(id);
  }

  focus() {
    (this.active?.view ? this.active : this.blocks[0])?.view.focus();
  }

  destroy() {
    this.gone = true;
    for (const nb of this.notebooks) nb.block?.destroy();
    for (const b of this.blocks) b.view.destroy();
    for (const f of this.forms) f.destroy();
    for (const w of this.widgets) w.destroy();
  }
}

/** Does a widget count over days, so the page's range applies: metrics, or plan and fact. */
function countsDays(def) {
  return Boolean(def?.series?.length) || def?.widget_kind === "core.task_plan";
}
