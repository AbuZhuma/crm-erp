// The workspace's structure (`/w/{ws}/structure`, docs/025): the whole section tree over
// the work area, each section with its tables and pages counted, renamed in place (a
// double click or F2) and archived from its row. Section builds of the collection on the
// left are dragged into the tree and installed right there (docs/074); a section or a
// build dropped under the tree goes last at the top. The side panel's tree does the same in
// little.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { draggable, dropZone } from "../ui/drag.js";
import { emptyState } from "../ui/empty.js";
import { icon } from "../ui/icon.js";
import { archiveSection, createCategory, createSection, moveToTop, placeBuild, renameSection } from "./section-dialogs.js";
import { sectionBuilds } from "../market/api.js";
import { sectionItems, sectionTree } from "./shell.js";

export class StructureScreen {
  constructor(app) {
    this.app = app;
    this.templates = el("aside", { class: "st-templates", "aria-label": t("structure_templates") });
    this.main = el("section", { class: "st-main", "aria-label": t("sections") });
    this.end = el("div", { class: "st-end" }, icon("plus"), el("span", {}, t("structure_drop_end")));
    this.tree = sectionTree(app, { label: t("sections"), openKey: "structure-open", rowExtra: (it) => this.extra(it) });
    this.tree.list.addEventListener("keydown", (e) => e.key === "F2" && this.renameAt(e.target.closest(".tree-row"), e));
    this.tree.list.addEventListener("dblclick", (e) => e.target.closest(".tree-label") && this.renameAt(e.target.closest(".tree-row"), e));
    dropZone(this.end, { over: (p) => this.endOver(p), leave: () => this.end.classList.remove("is-over"), drop: (p) => this.endDrop(p) });
    this.renaming = false;
    fill(app.body, el("div", { class: "structure" }, this.templates, this.main));
    const { store } = app;
    this.off = ["sections", "mine", "collections", "pages"].map((ev) => store.on(ev, () => this.draw()));
    this.builds = [];
    sectionBuilds()
      .then((list) => ((this.builds = list), this.draw()))
      .catch(() => {});
    this.update();
  }

  same() {
    return true;
  }

  get store() {
    return this.app.store;
  }

  /** May sections be made at the top of the workspace. */
  canTop() {
    return this.store.canWorkspace("section.configure") && !this.store.archived;
  }

  update() {
    this.app.setTitle(t("structure_title"));
    fill(
      this.app.actions,
      this.canTop() ? el("button", { type: "button", class: "btn", onclick: () => createCategory(this.app) }, icon("folder"), t("category_new")) : null,
      this.canTop() ? el("button", { type: "button", class: "btn btn-primary", onclick: () => createSection(this.app, null) }, icon("plus"), t("section_new")) : null,
    );
    this.draw();
  }

  draw() {
    // A name being typed is not taken away by a change from elsewhere; it is drawn after.
    if (this.renaming) return void (this.pending = true);
    this.pending = false;
    const items = sectionItems(this.store);
    this.tree.openAll(items);
    this.tree.render(items, null);
    const end = this.canTop() ? this.end : null;
    fill(this.main, items.length ? [this.tree.node, end] : [emptyState({ icon: "folder", title: t("structure_empty"), text: t("structure_empty_text") }), end]);
    fill(this.templates, this.buildList());
  }

  /** The counts and the tools of a section's row. */
  extra(it) {
    const { app, store } = this;
    const counts = it.heading ? null : el("span", { class: "st-counts text-muted" }, t("structure_counts", { tables: store.collectionsIn(it.id).length, pages: store.pagesIn(it.id).length }));
    if (!store.canSection("section.configure", it.id) || store.archived) return counts;
    const tool = (name, label, run) => el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small", title: label, "aria-label": `${label}: ${it.label}`, onclick: run }, icon(name));
    return [
      counts,
      el(
        "span",
        { class: "st-tools" },
        it.heading ? null : el("a", { class: "btn btn-ghost btn-icon btn-small", href: `/w/${store.ws.id}/s/${it.id}/build`, title: t("builder"), "aria-label": `${t("builder")}: ${it.label}` }, icon("builder")),
        tool("edit", t("rename"), (e) => this.renameAt(e.currentTarget.closest(".tree-row"), e)),
        tool("plus", t(it.heading ? "category_section_new" : "section_new_sub"), () => createSection(app, it.id)),
        tool("archive", t(it.heading ? "category_archive" : "section_archive"), () => archiveSection(app, it.id)),
      ),
    ];
  }

  /** The row's name becomes a field: Enter or leaving it saves, Esc keeps the old one. */
  renameAt(row, e) {
    const s = row && this.store.sections.get(row.dataset.id);
    if (!s || !this.store.canSection("section.configure", s.id) || row.querySelector(".st-name-input")) return;
    e.preventDefault();
    const label = row.querySelector(".tree-label");
    const input = el("input", { class: "input st-name-input", value: s.name, maxlength: "100", "aria-label": t("rename") });
    this.renaming = true;
    let done = false;
    const finish = async (save) => {
      if (done) return;
      done = true;
      const name = input.value.trim();
      if (save && name && name !== s.name) await renameSection(this.app, s.id, name);
      this.renaming = false;
      this.draw();
    };
    input.addEventListener("keydown", (ev) => {
      ev.stopPropagation();
      if (ev.key === "Enter") finish(true);
      else if (ev.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
    label.replaceWith(input);
    input.focus();
    input.select();
  }

  buildList() {
    const { app, store } = this;
    const can = this.canTop() || Object.values(store.mine.sections).some((atoms) => atoms.includes("section.configure"));
    const cards = this.builds.map((b) => {
      const name = title(b.title);
      const c = b.preview?.counts ?? {};
      // The button is the handle itself: a drag does not start from a button inside one.
      const main = el(
        "button",
        { type: "button", class: "st-template-main", title: can ? t("structure_templates_drag") : null, onclick: () => this.canTop() && createSection(app, null, { build: b.id }) },
        icon("template", "st-template-icon"),
        el("span", { class: "st-template-names" }, el("span", { class: "st-template-name" }, name), el("span", { class: "st-template-counts text-muted" }, t("structure_counts", { tables: c.tables ?? 0, pages: c.pages ?? 0 }))),
      );
      if (can) draggable(main, { start: () => ({ type: "palette", item: { kind: "build", id: b.id } }), label: () => name });
      return el("li", { class: "st-template" }, main);
    });
    return [
      el("h2", { class: "st-head" }, t("structure_templates")),
      can && cards.length ? el("p", { class: "st-hint text-muted" }, t("structure_templates_hint")) : null,
      cards.length ? el("ul", { class: "st-template-list" }, cards) : el("p", { class: "st-hint text-muted" }, t("section_collection_empty")),
      el("p", { class: "st-hint" }, el("a", { href: "/market?kind=section" }, t("section_find_market"))),
    ];
  }

  endOver(p) {
    const ok = (p.type === "tree" && this.store.sections.get(p.id)?.parent_id) || (p.type === "palette" && p.item.kind === "build");
    this.end.classList.toggle("is-over", Boolean(ok));
    return ok ? {} : null;
  }

  endDrop(p) {
    this.end.classList.remove("is-over");
    if (p.type === "tree") return moveToTop(this.app, p.id);
    return placeBuild(this.app, p.item.id, null, null);
  }

  destroy() {
    this.off.forEach((f) => f());
  }
}
