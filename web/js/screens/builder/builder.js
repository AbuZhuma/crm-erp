// The builder of a section (`/w/{ws}/s/{section}/build`, docs/025, docs/085): what can be
// added on the left, the section's page as it is shown in the middle, and the settings of
// what is chosen on the right. There is one place to build in — the page: a table made
// here stands on it at once. Every change is a command and is saved at once.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { dragging } from "../../ui/drag.js";
import { icon } from "../../ui/icon.js";
import { toast } from "../../ui/toast.js";
import { Canvas } from "./canvas.js";
import { drawPalette } from "./palette.js";
import { drawProps } from "./props.js";
import { BuilderLock } from "./lock.js";
import { createPage } from "./ops.js";
import { tableView } from "./place.js";

/** The id of the page a section without pages is shown as, until it is changed. */
export const DRAFT = "draft";

export class BuilderScreen {
  constructor(app, params) {
    this.app = app;
    this.id = params.section;
    /** What is chosen: `{ kind: "collection" | "form" | "page" | "block" | "rule", id, n? }`. */
    this.sel = null;
    /** The page open on the canvas. */
    this.pageId = null;
    this.items = null;
    this.paletteState = { q: "" };
    // Redrawing waits while something is dragged or typed in place (`holdDraw`).
    this.holds = 0;
    this.pending = false;
    // Records the server put into the page were picked for the section, not for here.
    app.store.first = null;
    this.palette = el("aside", { class: "builder-col builder-palette", "aria-label": t("pal_add") });
    this.main = el("section", { class: "builder-col builder-main", "aria-label": t("page") });
    this.props = el("aside", { class: "builder-col builder-props", "aria-label": t("properties") });
    this.canvas = new Canvas(this);
    const { store } = app;
    const redraw = () => this.update();
    this.off = [
      store.on("collections", () => (this.refresh(), redraw())),
      store.on("sections", redraw),
      store.on("pages", redraw),
      store.on("forms", redraw),
      store.on("mine", redraw),
      store.on("rules", redraw),
    ];
    store.loadRules().catch((e) => toast(errorText(e), { kind: "error" }));
    this.update();
    this.refresh();
    this.lock = new BuilderLock(this);
  }

  same(params) {
    return params.section === this.id;
  }

  get store() {
    return this.app.store;
  }

  get section() {
    return this.store.sections.get(this.id);
  }

  update() {
    const { store } = this;
    const section = this.section;
    if (!section || !store.canSection("section.configure", this.id) || store.archived) {
      this.app.setTitle(section ? section.name : t("not_found"));
      fill(this.app.actions);
      fill(this.app.body, el("p", { class: "message message-warning" }, section ? t("builder_denied") : t("section_gone")));
      return;
    }
    this.app.setTitle(t("builder_of", { name: section.name }));
    const base = `/w/${store.ws.id}/s/${this.id}`;
    fill(this.app.actions, this.lock?.note(), el("a", { class: "btn", href: `${base}/links` }, icon("link"), t("links")), el("a", { class: "btn", href: base }, icon("external"), t("builder_open")));
    if (!this.palette.isConnected) fill(this.app.body, el("div", { class: "builder" }, this.palette, this.main, this.props));
    if (!this.exists(this.sel)) this.sel = null;
    this.draw();
  }

  draw() {
    if (this.holds || dragging()) return void (this.pending = true);
    this.pending = false;
    // Read only while someone else sets the section up: seen, not touched.
    const busy = Boolean(this.lock?.other);
    for (const col of [this.palette, this.main, this.props]) col.inert = busy;
    fill(this.palette, drawPalette(this));
    this.canvas.draw();
    if (this.main.firstChild !== this.canvas.node) fill(this.main, this.canvas.node);
    fill(this.props, drawProps(this));
  }

  /** Hold redrawing; the returned function lets go, and the last one draws what came meanwhile. */
  holdDraw() {
    this.holds += 1;
    let done = false;
    return () => {
      if (done) return;
      done = true;
      this.holds -= 1;
      if (!this.holds && this.pending) this.draw();
    };
  }

  /** A palette card starts to be dragged; returns the payload. */
  dragStarted(p) {
    return p;
  }

  /** A drag ended: what changed while it went on is drawn now. */
  dragEnded() {
    if (this.pending) this.draw();
  }

  /** Is the chosen item still there (not archived by someone meanwhile)? */
  exists(sel) {
    if (!sel) return false;
    const { store } = this;
    if (sel.kind === "collection") return store.collections.get(sel.id)?.section_id === this.id;
    if (sel.kind === "form") return store.forms.has(sel.id);
    if (sel.kind === "rule") return store.rules?.get(sel.id)?.section_id === this.id;
    const page = this.pageById(sel.id);
    if (!page || (page.id !== DRAFT && (page.section_id !== this.id || page.archived_at))) return false;
    return sel.kind === "page" || sel.n < page.blocks.length;
  }

  select(sel) {
    this.sel = sel;
    if (sel && (sel.kind === "page" || sel.kind === "block")) this.pageId = sel.id;
    this.draw();
  }

  /** A page of the section by id; the draft one too. */
  pageById(id) {
    return id === DRAFT ? this.draft() : this.store.pages.get(id);
  }

  /**
   * A section without pages but with tables is shown as the page it would be: each table a
   * block. Nothing is saved until it is changed (`ensurePage`). Null when there are pages
   * or no tables.
   */
  draft() {
    const { store } = this;
    if (store.pagesIn(this.id).length) return null;
    const blocks = store
      .collectionsIn(this.id)
      .map((c) => ({ c, view: tableView(store, c) }))
      .filter((x) => x.view)
      .map((x) => ({ view: x.view.id, collection: x.c.id }));
    return blocks.length ? { id: DRAFT, name: t("page_main"), blocks, draft: true } : null;
  }

  /** The page open on the canvas: the one last opened, or the section's first, or the draft one. */
  currentPage() {
    const pages = this.store.pagesIn(this.id);
    const page = pages.find((p) => p.id === this.pageId) ?? pages[0] ?? this.draft();
    this.pageId = page?.id ?? null;
    return page;
  }

  showPage(id) {
    this.select({ kind: "page", id });
  }

  /**
   * The page a change goes to, saved: `page` itself, or the draft one made real — «Главная»
   * with every table of the section, so none of them drops out of sight. With no page and
   * no tables, a new empty «Главная». Null when it could not be made.
   */
  async ensurePage(page = this.currentPage()) {
    if (page && page.id !== DRAFT) return this.store.pages.get(page.id) ?? page;
    const draft = this.draft();
    const made = await createPage(this.store, this.id, t("page_main"), draft?.blocks ?? []);
    if (!made) return null;
    this.pageId = made.id;
    if (this.sel?.id === DRAFT) this.sel = { ...this.sel, id: made.id };
    return made;
  }

  /** The page of the chosen page or block. */
  page() {
    const s = this.sel;
    return s && (s.kind === "page" || s.kind === "block") ? this.pageById(s.id) : null;
  }

  /** Tables of the section that no page shows: offered on the left to be put back. */
  offPage() {
    const { store } = this;
    const pages = store.pagesIn(this.id);
    if (!pages.length) return [];
    const shown = new Set(pages.flatMap((p) => p.blocks.map((blk) => blk.collection).filter(Boolean)));
    return store.collectionsIn(this.id).filter((c) => !shown.has(c.id));
  }

  /** What fits, again: it changes with every collection made or archived. */
  async refresh() {
    try {
      this.items = await api.get(this.store.path(`/sections/${this.id}/compatible`));
    } catch (e) {
      this.items = { error: errorText(e) };
    }
    if (!this.section) return;
    if (this.holds || dragging()) this.pending = true;
    else fill(this.palette, drawPalette(this));
  }

  destroy() {
    this.off.forEach((f) => f());
    this.lock.destroy();
  }
}
