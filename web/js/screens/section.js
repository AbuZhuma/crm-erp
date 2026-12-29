// A section. With pages, its pages are tabs (`?page=`) and the chosen one shows its
// blocks; without pages, its collections are tabs (`?c=`), each a table. `?record=` is
// the record open in the panel, so a link or a reload shows the same thing.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { menuButton } from "../ui/menu.js";
import { icon } from "../ui/icon.js";
import { emptyState } from "../ui/empty.js";
import { tabs } from "../ui/tabs.js";
import { CollectionView } from "./collection-view.js";
import { PageView } from "./page-view.js";
import { collectionMenu, createCollection } from "./collection-dialogs.js";
import { sectionMenu } from "./section-dialogs.js";

export class SectionScreen {
  constructor(app, params, query) {
    this.app = app;
    this.id = params.section;
    this.view = null;
    this.tabsNode = el("div", { class: "section-tabs" });
    this.main = el("div", { class: "section-main" });
    fill(app.body, el("div", { class: "section" }, this.tabsNode, this.main));
    const { store } = app;
    const again = () => this.update(new URLSearchParams(location.search));
    this.off = [store.on("collections", again), store.on("sections", again), store.on("pages", again), store.on("mine", () => this.drawTabs())];
    this.keys = (e) => this.key(e);
    document.addEventListener("keydown", this.keys);
    app.panel.onClose = () => {
      app.router.setQuery({ record: null, ...(this.pageId ? { c: null } : {}) });
      this.view?.markOpen(null);
      this.view?.focus();
    };
    app.panel.formFor = (collId) => this.view?.formFor?.(collId) ?? null;
    this.update(query);
  }

  same(params) {
    return params.section === this.id;
  }

  get store() {
    return this.app.store;
  }

  get base() {
    return `/w/${this.store.ws.id}/s/${this.id}`;
  }

  canConfigure() {
    return this.store.canSection("section.configure", this.id) && !this.store.archived;
  }

  /** Collections of the section the caller reads, by position. */
  collections() {
    return this.store.collectionsIn(this.id).filter((c) => this.store.canCollection("records.read", c.id));
  }

  update(query) {
    const { store } = this;
    const section = store.sections.get(this.id);
    if (!section) return this.gone();
    if (section.kind === "category") return this.category(section);
    this.app.setTitle(section.name);
    fill(
      this.app.actions,
      this.canConfigure() ? el("a", { class: "btn", href: `${this.base}/build` }, icon("builder"), t("builder")) : null,
      this.canConfigure() ? menuButton(t("actions"), () => sectionMenu(this.app, this.id), "btn btn-ghost btn-icon") : null,
    );
    this.pages = store.pagesIn(this.id);
    if (this.pages.length) this.showPage(query);
    else this.showCollection(query);
    this.drawTabs();
    if (!this.view) return;
    const record = query.get("record");
    if (record) {
      this.view.markOpen(record);
      this.app.panel.open(this.current, record);
    } else if (this.app.panel.isOpen && this.app.panel.record) {
      this.app.panel.close({ ask: false });
    }
  }

  gone() {
    this.app.setTitle(t("not_found"));
    this.drop();
    fill(this.app.actions);
    fill(this.tabsNode);
    fill(this.main, el("p", { class: "message message-warning" }, t("section_gone")));
  }

  /** A category has no page of its own; its address says so. */
  category(section) {
    this.app.setTitle(section.name);
    this.drop();
    fill(this.app.actions, this.canConfigure() ? menuButton(t("actions"), () => sectionMenu(this.app, this.id), "btn btn-ghost btn-icon") : null);
    fill(this.tabsNode);
    fill(this.main, emptyState({ icon: "folder", title: section.name, text: t("category_page", { name: section.name }) }));
  }

  drop() {
    this.view?.destroy();
    this.view = null;
  }

  show(view) {
    this.drop();
    this.view = view;
    fill(this.main, view.node);
  }

  showPage(query) {
    const page = this.pages.find((p) => p.id === query.get("page")) ?? this.pages[0];
    this.pageId = page.id;
    // A changed page (new revision) is drawn again; the same one keeps its tables.
    if (this.view?.page !== page) this.show(new PageView(this.app, page, { onOpen: (row, b, field) => this.openRecord(row.id, b.collId, field), onNew: (b, start) => this.newRecord(b.collId, start) }));
    else this.view.update(query);
    // A record a widget opened may be of a table no block shows: `c` says which.
    const asked = query.get("record") && query.get("c");
    this.current = (asked && this.store.collections.has(asked) ? asked : null) ?? this.view.active?.collId ?? this.view.blocks[0]?.collId ?? null;
  }

  showCollection(query) {
    this.pageId = null;
    const list = this.collections();
    const current = list.find((c) => c.id === query.get("c")) ?? list[0] ?? null;
    this.current = current?.id ?? null;
    if (!current) return this.empty();
    if (this.view instanceof CollectionView && this.view.id === current.id) return;
    this.show(new CollectionView(this.app, current.id, { onOpen: (row, field) => this.openRecord(row.id, current.id, field), onNew: () => this.newRecord(current.id) }));
  }

  drawTabs() {
    if (this.store.sections.get(this.id)?.kind === "category") return fill(this.tabsNode);
    if (this.pages?.length) {
      const items = this.pages.map((p) => ({ id: p.id, label: p.name, href: `${this.base}?page=${p.id}` }));
      return fill(this.tabsNode, this.pages.length > 1 ? tabs(items, this.pageId, { label: t("pages") }) : null);
    }
    const { store } = this;
    const list = this.collections();
    const canAdd = this.canConfigure();
    const add = canAdd ? el("button", { type: "button", class: "tab tab-add", title: t("collection_new"), "aria-label": t("collection_new"), onclick: () => createCollection(this.app, this.id) }, icon("plus")) : null;
    const configure = this.current && store.canCollection("section.configure", this.current) && !store.archived ? menuButton(t("actions"), () => collectionMenu(this.app, this.current), "btn btn-ghost btn-icon tab-menu") : null;
    if (!list.length && !canAdd) return fill(this.tabsNode);
    fill(this.tabsNode, tabs(list.map((c) => ({ id: c.id, label: c.name, href: `${this.base}?c=${c.id}` })), this.current, { label: t("collections"), extra: [configure, add].filter(Boolean) }));
  }

  empty() {
    this.drop();
    const canAdd = this.canConfigure();
    fill(
      this.main,
      emptyState({
        icon: "table",
        title: t("section_empty"),
        text: canAdd ? t("section_empty_text") : t("section_empty_reader"),
        actions: canAdd
          ? [
              el("button", { type: "button", class: "btn btn-primary", onclick: () => createCollection(this.app, this.id) }, icon("plus"), t("collection_new")),
              el("a", { class: "btn", href: `${this.base}/build` }, icon("builder"), t("builder")),
            ]
          : [],
      }),
    );
  }

  /** `field`: `source.id` of the clicked column; the form opens at it. */
  openRecord(id, collId, field = null) {
    this.current = collId;
    this.app.router.setQuery({ record: id, ...(this.pageId ? { c: collId } : {}) });
    this.view?.markOpen(id);
    this.app.panel.open(collId, id, { field });
  }

  /** A new record in `collId`, or where the person works now; `start`: its first values. */
  newRecord(collId = this.view?.active?.collId ?? this.current, start = null) {
    if (!collId || !this.store.canCollection("records.create", collId) || this.store.archived) return;
    this.current = collId;
    this.app.router.setQuery({ record: null });
    this.view?.markOpen(null);
    this.app.panel.openNew(collId, start);
  }

  /** "N": a new record, unless typing somewhere or a dialog is open. */
  key(e) {
    if (e.key !== "n" && e.key !== "N") return;
    if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented) return;
    if (e.target.closest("input, textarea, select, [contenteditable], dialog, .popover")) return;
    e.preventDefault();
    this.newRecord();
  }

  destroy() {
    this.off.forEach((f) => f());
    document.removeEventListener("keydown", this.keys);
    this.drop();
    this.app.panel.onClose = null;
    this.app.panel.formFor = null;
    this.app.panel.close({ ask: false });
  }
}
