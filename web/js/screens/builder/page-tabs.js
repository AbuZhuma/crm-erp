// The section's pages as tabs over the canvas (docs/025). A tab opens its page; it is
// dragged to another place, renamed on a double click or F2, moved with Alt and the
// arrows. A block or a palette card dropped on another page's tab goes to that page's end.
// Tabs that do not fit go on a second line, so they are placed by line and by x.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { confirmDialog } from "../../ui/dialog.js";
import { draggable, dropZone } from "../../ui/drag.js";
import { wrapIndex } from "../../ui/drag-geometry.js";
import { icon } from "../../ui/icon.js";
import { menuButton } from "../../ui/menu.js";
import { archivePage, createPage, updatePage } from "./ops.js";
import { BLOCK_KINDS, dropBlock, dropItem } from "./place.js";
import { detailTitle } from "./names.js";
import { knownRights } from "../../market/api.js";
import { makeBuild } from "../../market/make.js";

export class PageTabs {
  constructor(b) {
    this.b = b;
    this.list = el("div", { class: "pc-tablist", role: "tablist", "aria-label": t("pages") });
    this.mark = el("div", { class: "pc-tab-mark", hidden: true });
    this.node = el("div", { class: "pc-tabs" }, this.list, this.mark);
    this.list.addEventListener("keydown", (e) => this.key(e));
    dropZone(this.node, { over: (p, x, y) => this.over(p, x, y), leave: () => this.clear(), drop: (p, hint) => this.drop(p, hint) });
  }

  draw(pages, current) {
    const add = el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small pc-tab-add", title: t("page_new"), "aria-label": t("page_new"), onclick: () => this.add() }, icon("plus"));
    fill(this.list, pages.map((p) => this.tab(p, p.id === current?.id)), add);
  }

  tab(p, active) {
    const { b } = this;
    const node = el(
      "div",
      { class: `pc-tab${active ? " is-active" : ""}${p.draft ? " is-draft" : ""}`, role: "tab", tabindex: active ? "0" : "-1", "aria-selected": String(active), dataset: { id: p.id }, onclick: () => !active && b.showPage(p.id), ondblclick: () => this.rename(p.id) },
      el("span", { class: "pc-tab-name" }, p.name),
      active && !p.draft ? menuButton(t("actions"), () => this.menu(p), "btn btn-ghost btn-icon btn-small pc-tab-menu") : null,
    );
    if (!p.draft) draggable(node, { start: () => ({ type: "page", id: p.id }), label: () => p.name, onEnd: () => b.dragEnded() });
    return node;
  }

  menu(p) {
    const archive = async () => {
      if (await confirmDialog(t("page_archive"), t("page_archive_text", { name: p.name }), { confirm: t("page_archive"), danger: true })) archivePage(this.b.store, p);
    };
    return [
      { label: t("rename"), icon: "edit", run: () => this.rename(p.id) },
      knownRights()?.publisher && p.blocks.length ? { label: t("mk_make_blocks"), icon: "template", run: () => this.makeBuild(p) } : null,
      "-",
      { label: t("page_archive"), icon: "archive", danger: true, run: archive },
    ];
  }

  /** Some of the page's blocks as a build of the marketplace (docs/072). */
  makeBuild(p) {
    const { store } = this.b;
    const viewLabel = (blk) => {
      const table = store.collections.get(blk.collection)?.name ?? "";
      const view = detailTitle(store, blk.view);
      return view === table ? view : `${table} · ${view}`;
    };
    const label = (blk) => (blk.widget || blk.def ? blk.title || title(blk.def?.title) || detailTitle(store, blk.widget) : viewLabel(blk));
    makeBuild({ from: { workspace: store.ws.id, page: p.id }, name: p.name, blocks: p.blocks, blockLabel: label });
  }

  /** A new page, open and with its name ready to be typed. */
  async add() {
    const { b } = this;
    // The draft page is saved first: a second page would hide the tables it shows.
    if (b.currentPage()?.draft && !(await b.ensurePage())) return;
    const p = await createPage(b.store, b.id, t("page_new_n", { n: b.store.pagesIn(b.id).length + 1 }));
    if (!p) return;
    b.showPage(p.id);
    this.rename(p.id);
  }

  /** The tab's name becomes a field: Enter or leaving it saves, Esc keeps the old one. */
  async rename(id) {
    const { b } = this;
    if (id === "draft") {
      const made = await b.ensurePage();
      if (!made) return;
      b.draw();
      id = made.id;
    }
    const tab = this.list.querySelector(`.pc-tab[data-id="${CSS.escape(id)}"]`);
    const page = b.store.pages.get(id);
    if (!tab || !page) return;
    const input = el("input", { class: "input pc-tab-input", value: page.name, maxlength: "100", "aria-label": t("rename") });
    const release = b.holdDraw();
    let done = false;
    const finish = async (save) => {
      if (done) return;
      done = true;
      const name = input.value.trim();
      const now = b.store.pages.get(id);
      if (save && name && now && name !== now.name) await updatePage(b.store, now, { name });
      release();
      b.draw();
    };
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter") finish(true);
      else if (e.key === "Escape") finish(false);
    });
    input.addEventListener("blur", () => finish(true));
    input.addEventListener("click", (e) => e.stopPropagation());
    tab.querySelector(".pc-tab-name").replaceWith(input);
    input.focus();
    input.select();
  }

  /** Arrows go along the tabs, Enter opens, F2 renames, Alt with an arrow moves the page. */
  key(e) {
    const tab = e.target.closest?.(".pc-tab");
    if (!tab || e.target !== tab) return;
    const tabs = [...this.list.querySelectorAll(".pc-tab")];
    const i = tabs.indexOf(tab);
    const id = tab.dataset.id;
    const step = e.key === "ArrowLeft" ? -1 : e.key === "ArrowRight" ? 1 : 0;
    if (step && e.altKey) this.move(id, i + (step > 0 ? 2 : -1));
    else if (step) tabs[i + step]?.focus();
    else if (e.key === "Enter" || e.key === " ") this.b.showPage(id);
    else if (e.key === "F2") this.rename(id);
    else return;
    e.preventDefault();
  }

  /** The page to place `at` among the tabs (counted with itself). */
  move(id, at) {
    const { store } = this.b;
    const pages = store.pagesIn(this.b.id);
    const from = pages.findIndex((p) => p.id === id);
    if (from < 0 || at < 0 || at > pages.length || at === from || at === from + 1) return;
    this.b.focusTab = id;
    updatePage(store, pages[from], { position: at > from ? at - 1 : at });
  }

  over(p, x, y) {
    this.clear();
    const tabs = [...this.list.querySelectorAll(".pc-tab")];
    if (p.type === "page") {
      const rects = tabs.map((n) => n.getBoundingClientRect());
      const at = wrapIndex(rects, x, y);
      this.showMark(rects, at);
      return { at };
    }
    const tab = document.elementFromPoint(x, y)?.closest(".pc-tab");
    if (!tab || !this.list.contains(tab)) return null;
    if (p.type === "block" && p.page === tab.dataset.id) return null;
    if (p.type === "palette" && !BLOCK_KINDS.has(p.item.kind)) return null;
    if (p.type !== "block" && p.type !== "palette") return null;
    tab.classList.add("is-target");
    return { page: tab.dataset.id };
  }

  showMark(rects, at) {
    if (!rects.length) return;
    const box = this.node.getBoundingClientRect();
    const r = rects[Math.min(at, rects.length - 1)];
    const x = at >= rects.length ? r.right : r.left;
    this.mark.hidden = false;
    this.mark.style.left = `${x - box.left - 1}px`;
    this.mark.style.top = `${r.top - box.top}px`;
    this.mark.style.height = `${r.bottom - r.top}px`;
  }

  clear() {
    this.mark.hidden = true;
    this.list.querySelectorAll(".is-target").forEach((n) => n.classList.remove("is-target"));
  }

  drop(p, hint) {
    const { b } = this;
    if (p.type === "page") return this.move(p.id, hint.at);
    const page = b.pageById(hint.page);
    if (!page) return null;
    if (p.type === "block") return dropBlock(b, p.page, p.n, page, null);
    return dropItem(b, p.item, page, null);
  }
}
