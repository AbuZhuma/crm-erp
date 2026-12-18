// A section: its collections as tabs, the chosen one as a table, a record in the panel.
// The address keeps the state: `?c=` the collection, `?record=` the open record, so a
// link or a reload shows the same thing.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { menuButton } from "../ui/menu.js";
import { tabs } from "../ui/tabs.js";
import { CollectionView } from "./collection-view.js";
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
    this.off = [
      store.on("collections", () => this.update(new URLSearchParams(location.search))),
      store.on("sections", () => this.update(new URLSearchParams(location.search))),
      store.on("mine", () => this.drawTabs()),
    ];
    this.keys = (e) => this.key(e);
    document.addEventListener("keydown", this.keys);
    app.panel.onClose = () => {
      app.router.setQuery({ record: null });
      this.view?.markOpen(null);
      this.view?.focus();
    };
    this.update(query);
  }

  same(params) {
    return params.section === this.id;
  }

  get store() {
    return this.app.store;
  }

  /** Collections of the section the caller reads, by position. */
  collections() {
    return this.store.collectionsIn(this.id).filter((c) => this.store.canCollection("records.read", c.id));
  }

  update(query) {
    const { store } = this;
    const section = store.sections.get(this.id);
    if (!section) {
      this.app.setTitle(t("not_found"));
      this.view?.destroy();
      this.view = null;
      fill(this.tabsNode);
      fill(this.main, el("p", { class: "message message-warning" }, t("section_gone")));
      return;
    }
    this.app.setTitle(section.name);
    fill(this.app.actions, store.canSection("section.configure", this.id) && !store.archived ? menuButton(t("actions"), () => sectionMenu(this.app, this.id), "btn btn-icon") : null);
    const list = this.collections();
    const current = list.find((c) => c.id === query.get("c")) ?? list[0] ?? null;
    this.current = current?.id ?? null;
    this.drawTabs();
    if (!current) return this.empty();
    if (this.view?.id !== current.id) {
      this.view?.destroy();
      this.view = new CollectionView(this.app, current.id, {
        onOpen: (row) => this.openRecord(row.id),
        onNew: () => this.newRecord(),
      });
      fill(this.main, this.view.node);
    }
    const record = query.get("record");
    if (record) {
      this.view.markOpen(record);
      this.app.panel.open(current.id, record);
    } else if (this.app.panel.isOpen && this.app.panel.record) {
      this.app.panel.close({ ask: false });
    }
  }

  drawTabs() {
    const { store } = this;
    const list = this.collections();
    const base = `/w/${store.ws.id}/s/${this.id}`;
    const canAdd = store.canSection("section.configure", this.id) && !store.archived;
    const add = canAdd ? el("button", { type: "button", class: "tab tab-add", title: t("collection_new"), "aria-label": t("collection_new"), onclick: () => createCollection(this.app, this.id) }, "+") : null;
    const configure = this.current && store.canCollection("section.configure", this.current) && !store.archived ? menuButton(t("actions"), () => collectionMenu(this.app, this.current), "btn btn-ghost btn-icon tab-menu") : null;
    if (!list.length && !canAdd) return fill(this.tabsNode);
    fill(this.tabsNode, tabs(list.map((c) => ({ id: c.id, label: c.name, href: `${base}?c=${c.id}` })), this.current, { label: t("collections"), extra: [configure, add].filter(Boolean) }));
  }

  empty() {
    this.view?.destroy();
    this.view = null;
    const canAdd = this.store.canSection("section.configure", this.id) && !this.store.archived;
    fill(
      this.main,
      el(
        "div",
        { class: "empty-state" },
        el("h2", {}, t("section_empty")),
        el("p", { class: "text-muted" }, canAdd ? t("section_empty_text") : t("section_empty_reader")),
        canAdd ? el("button", { type: "button", class: "btn btn-primary", onclick: () => createCollection(this.app, this.id) }, t("collection_new")) : null,
      ),
    );
  }

  openRecord(id) {
    this.app.router.setQuery({ record: id });
    this.view?.markOpen(id);
    this.app.panel.open(this.current, id);
  }

  newRecord() {
    if (!this.current || !this.store.canCollection("records.create", this.current) || this.store.archived) return;
    this.app.router.setQuery({ record: null });
    this.view?.markOpen(null);
    this.app.panel.openNew(this.current);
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
    this.view?.destroy();
    this.app.panel.onClose = null;
    this.app.panel.close({ ask: false });
  }
}
