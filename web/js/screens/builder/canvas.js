// The page canvas of the builder (docs/025, docs/085): the section's pages as tabs (a
// section without pages as the draft page it would be) and the open page as the grid it is
// shown in — four columns, a table across all of them, a widget as wide
// as its block says. Blocks show what they are, not their data, so the canvas opens at
// once and shows how the page is made. Palette cards are dragged onto it, blocks within it
// or onto another page's tab, a widget's right edge sets its width; the keyboard does the
// same: arrows choose, Alt with arrows moves, Alt+Shift with ←/→ widens, Delete removes.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { draggable, dropZone } from "../../ui/drag.js";
import { flowIndex, flowMark, snapSpan } from "../../ui/drag-geometry.js";
import { emptyState } from "../../ui/empty.js";
import { icon } from "../../ui/icon.js";
import { META } from "../table-state.js";
import { setBlock } from "./ops.js";
import { PageTabs } from "./page-tabs.js";
import { viewIcon, widgetIcon } from "./names.js";
import { notebookSettings } from "../notebook-view/settings.js";
import { BLOCK_KINDS, copyBlock, dropBlock, dropItem, removeBlock } from "./place.js";
import { isWidget, widgetOf } from "../../core/blocks.js";

/** The grid's gap in px, as `.pc-grid` sets it. */
const GAP = 12;
/** Columns a table block names on its card; the rest are counted. */
const SHOWN_COLUMNS = 10;

export class Canvas {
  constructor(b) {
    this.b = b;
    this.tabs = new PageTabs(b);
    this.grid = el("div", { class: "pc-grid", role: "list", "aria-label": t("blocks") });
    this.mark = el("div", { class: "pc-mark", hidden: true });
    this.body = el("div", { class: "pc-body" }, this.grid, this.mark);
    this.keys = el("p", { class: "pc-keys text-muted" }, t("canvas_keys"));
    this.note = el("p", { class: "pc-note message", hidden: true }, t("draft_note"));
    this.node = el("div", { class: "pc" }, this.tabs.node, this.note, this.body, this.keys);
    this.grid.addEventListener("keydown", (e) => this.key(e));
    this.body.addEventListener("click", (e) => (e.target === this.body || e.target === this.grid) && this.b.currentPage() && this.b.showPage(this.b.currentPage().id));
    dropZone(this.body, { over: (p, x, y) => this.over(p, x, y), leave: () => this.clear(), drop: (p, hint) => this.drop(p, hint) });
  }

  get store() {
    return this.b.store;
  }

  draw() {
    const { b } = this;
    const page = b.currentPage();
    const pages = page?.draft ? [page] : this.store.pagesIn(b.id);
    // Focus stays on the chosen block or tab through a redraw.
    const hadFocus = this.node.contains(document.activeElement);
    this.tabs.draw(pages, page);
    this.note.hidden = !page?.draft;
    this.keys.hidden = !page?.blocks.length;
    this.grid.classList.toggle("is-empty", !page?.blocks.length);
    if (!page) fill(this.grid, emptyState({ icon: "table", title: t("canvas_no_pages"), text: t("canvas_no_pages_text") }));
    else if (!page.blocks.length) fill(this.grid, el("div", { class: "pc-drop-here" }, icon("plus"), el("span", {}, t("canvas_drop"))));
    else fill(this.grid, page.blocks.map((blk, n) => this.card(page, n, blk)));
    const focusTab = b.focusTab && this.tabs.list.querySelector(`.pc-tab[data-id="${CSS.escape(b.focusTab)}"]`);
    b.focusTab = null;
    if (focusTab) focusTab.focus();
    else if (hadFocus && b.sel?.kind === "block") this.grid.querySelector(`.pc-block[data-n="${b.sel.n}"]`)?.focus();
  }

  chosen(page, n) {
    const s = this.b.sel;
    return s?.kind === "block" && s.id === page.id && s.n === n;
  }

  card(page, n, block) {
    const { b } = this;
    const widget = isWidget(block);
    const look = widget ? this.widgetLook(block) : this.tableLook(block, page, n);
    const span = widget ? Math.min(4, Math.max(1, block.width ?? 2)) : 4;
    const tools = el(
      "span",
      { class: "pc-tools" },
      el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small", title: t("block_copy"), "aria-label": t("block_copy"), onclick: (e) => (e.stopPropagation(), copyBlock(b, page, n)) }, icon("copy")),
      el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small btn-danger", title: `${t("block_remove")} (Delete)`, "aria-label": t("block_remove"), onclick: (e) => (e.stopPropagation(), removeBlock(b, page, n)) }, icon("trash")),
    );
    const node = el(
      "div",
      {
        class: `pc-block span-${span}${widget ? " is-widget" : ""}${this.chosen(page, n) ? " is-selected" : ""}`,
        role: "listitem",
        tabindex: "0",
        "aria-label": `${look.kind}: ${look.name}`,
        "aria-current": this.chosen(page, n) ? "true" : null,
        dataset: { n: String(n) },
        onclick: () => this.choose(page, n),
        onfocus: () => this.choose(page, n),
      },
      el("div", { class: "pc-head" }, icon("grip", "pc-grip"), icon(look.icon, "pc-kind"), el("span", { class: "pc-title" }, look.name), tools),
      el("div", { class: "pc-sub text-muted" }, look.kind),
      look.body,
    );
    if (widget) node.append(this.resizer(node, page, n, span));
    draggable(node, { start: () => ({ type: "block", page: page.id, n }), label: () => look.name, onEnd: () => b.dragEnded() });
    return node;
  }

  choose(page, n) {
    if (!this.chosen(page, n)) this.b.select({ kind: "block", id: page.id, n });
  }

  tableLook(block, page, n) {
    const { store } = this;
    const view = store.views.get(block.view);
    const coll = store.collections.get(block.collection);
    if (!coll) return this.goneLook(view, page, n);
    const fields = coll ? store.fieldsOf(coll.id) : [];
    const label = (id) => {
      const meta = META.find((m) => m.id === id);
      return meta ? t(meta.label) : title(fields.find((f) => f.id === id)?.title) || id;
    };
    const listed = block.columns ?? view?.columns ?? [];
    const columns = (listed.length ? listed : fields.map((f) => f.id)).map(label);
    const filters = (block.filters ?? view?.filters ?? []).length;
    const form = block.groups ? t("form_block") : block.form ? title(store.packageForms.get(block.form)?.title) || store.forms.get(block.form)?.name : null;
    const facts = [notebookFact(store, block, view), filters ? t("block_filters_n", { n: filters }) : null, form ? t("block_form", { name: form }) : null].filter(Boolean);
    return {
      icon: viewIcon(view),
      name: coll.section_id === this.b.id ? coll.name : `${coll.name} · ${store.sections.get(coll.section_id)?.name ?? t("section_hidden")}`,
      kind: title(view?.title) || block.view,
      body: el(
        "div",
        { class: "pc-body-table" },
        el("ul", { class: "pc-cols" }, columns.slice(0, SHOWN_COLUMNS).map((c) => el("li", {}, c)), columns.length > SHOWN_COLUMNS ? el("li", { class: "pc-more" }, `+${columns.length - SHOWN_COLUMNS}`) : null),
        facts.length ? el("div", { class: "pc-facts text-muted" }, facts.join(" · ")) : null,
      ),
    };
  }

  /** A block whose table was archived elsewhere: it says so and offers to go. */
  goneLook(view, page, n) {
    const remove = el("button", { type: "button", class: "btn btn-small", onclick: (e) => (e.stopPropagation(), removeBlock(this.b, page, n)) }, t("block_remove"));
    return { icon: "archive", name: t("block_gone"), kind: title(view?.title) || "", body: el("div", { class: "pc-body-table" }, remove) };
  }

  widgetLook(block) {
    const { store } = this;
    const def = widgetOf(store, block);
    const kind = store.catalog.widget_kinds.find((k) => k.id === def?.widget_kind);
    const tables = Object.values(block.targets ?? {}).map((id) => store.collections.get(id)?.name).filter(Boolean);
    return {
      icon: widgetIcon(def),
      name: def ? title(def.title) : block.widget,
      kind: title(kind?.title) || t("kind_widget"),
      body: el("div", { class: "pc-body-widget" }, icon(widgetIcon(def), "pc-art"), tables.length ? el("div", { class: "pc-facts text-muted" }, tables.join(", ")) : null),
    };
  }

  /** The right edge of a widget: pulled, it snaps to whole columns; saved when let go. */
  resizer(card, page, n, span) {
    const handle = el("div", { class: "pc-resize", "data-no-drag": "", title: t("widget_width"), "aria-hidden": "true" });
    handle.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      const grid = this.grid.getBoundingClientRect();
      const col = (grid.width - GAP * 3) / 4;
      const left = card.getBoundingClientRect().left;
      let now = span;
      const release = this.b.holdDraw();
      handle.setPointerCapture(e.pointerId);
      card.classList.add("is-resizing");
      card.dataset.width = t("widget_width_n", { n: now });
      const move = (ev) => {
        const next = snapSpan(ev.clientX - left, col, GAP);
        if (next === now) return;
        card.classList.replace(`span-${now}`, `span-${next}`);
        now = next;
        card.dataset.width = t("widget_width_n", { n: now });
      };
      const up = () => {
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", up);
        handle.removeEventListener("pointercancel", up);
        card.classList.remove("is-resizing");
        release();
        if (now !== span) this.setWidth(page.id, n, now);
      };
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", up);
      handle.addEventListener("pointercancel", up);
    });
    return handle;
  }

  async setWidth(pageId, n, width) {
    const page = this.store.pages.get(pageId);
    const block = page?.blocks[n];
    if (!isWidget(block) || (block.width ?? 2) === width) return;
    const p = await setBlock(this.store, page, n, { ...block, width });
    if (p) this.b.select({ kind: "block", id: p.id, n });
  }

  key(e) {
    const card = e.target.closest?.(".pc-block");
    if (!card || e.target !== card) return;
    const { b } = this;
    const page = b.currentPage();
    const n = Number(card.dataset.n);
    const count = page.blocks.length;
    const back = e.key === "ArrowLeft" || e.key === "ArrowUp";
    const on = e.key === "ArrowRight" || e.key === "ArrowDown";
    const focus = (k) => this.grid.querySelector(`.pc-block[data-n="${k}"]`)?.focus();
    if (e.altKey && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
      const block = page.blocks[n];
      if (isWidget(block)) this.setWidth(page.id, n, Math.min(4, Math.max(1, (block.width ?? 2) + (e.key === "ArrowRight" ? 1 : -1))));
    } else if (e.altKey && back && n > 0) dropBlock(b, page.id, n, page, n - 1);
    else if (e.altKey && on && n < count - 1) dropBlock(b, page.id, n, page, n + 2);
    else if (!e.altKey && back) focus(n - 1);
    else if (!e.altKey && on) focus(n + 1);
    else if (e.key === "Home") focus(0);
    else if (e.key === "End") focus(count - 1);
    else if (e.key === "Delete" || e.key === "Backspace") removeBlock(b, page, n);
    else return;
    e.preventDefault();
  }

  /** Where a dragged thing would land on the open page, with the mark that shows it. */
  over(p, x, y) {
    this.clear();
    const page = this.b.currentPage();
    if (p.type === "palette" && !BLOCK_KINDS.has(p.item.kind)) return null;
    if (p.type === "block" && p.page !== page?.id) return null;
    if (p.type !== "palette" && p.type !== "block") return null;
    const cards = [...this.grid.querySelectorAll(".pc-block")];
    if (!cards.length) {
      this.grid.classList.add("is-over");
      return { at: 0 };
    }
    const rects = cards.map((c) => c.getBoundingClientRect());
    const at = flowIndex(rects, x, y);
    const m = flowMark(rects, at, this.grid.getBoundingClientRect().width, GAP);
    const box = this.body.getBoundingClientRect();
    Object.assign(this.mark.style, { left: `${m.x - box.left + this.body.scrollLeft}px`, top: `${m.y - box.top + this.body.scrollTop}px`, width: `${m.w}px`, height: `${m.h}px` });
    this.mark.hidden = false;
    return { at };
  }

  clear() {
    this.mark.hidden = true;
    this.grid.classList.remove("is-over");
    this.grid.querySelectorAll(".is-target").forEach((c) => c.classList.remove("is-target"));
  }

  drop(p, hint) {
    const page = this.b.currentPage();
    if (p.type === "block") return dropBlock(this.b, p.page, p.n, page, hint.at);
    return dropItem(this.b, p.item, page, hint.at);
  }
}

/** What a notebook block shows: its text, by which choice. */
function notebookFact(store, block, view) {
  if (view?.view_kind !== "core.notebook") return null;
  const s = notebookSettings(store, block, view);
  return s ? t("nb_facts", { text: title(s.text.title), by: title(s.by.title) }) : t("nb_needs");
}
