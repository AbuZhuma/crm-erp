// The builder of a section (`/w/{ws}/s/{section}/build`, docs/025): the palette of what
// fits on the left, the settings of what is chosen on the right, and in the middle one of
// three modes — the pages as the canvas they are shown in, the section's tables with
// their forms and rules, or the scheme of how it all connects. Every change is a command
// and is saved at once.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { openDialog } from "../../ui/dialog.js";
import { dragging } from "../../ui/drag.js";
import { icon } from "../../ui/icon.js";
import { Select } from "../../ui/select.js";
import { tabs } from "../../ui/tabs.js";
import { toast } from "../../ui/toast.js";
import { Canvas } from "./canvas.js";
import { drawPalette } from "./palette.js";
import { TablesMode } from "./tables.js";
import { drawProps } from "./props.js";
import { later } from "./later.js";
import { BuilderLock } from "./lock.js";

const MODES = ["pages", "tables", "scheme"];
const MODE_KEY = "builder-mode";
/** Palette kinds that go only onto the tables mode. */
const TABLE_KINDS = new Set(["process", "action", "rule"]);

export class BuilderScreen {
  constructor(app, params) {
    this.app = app;
    this.id = params.section;
    /** What is chosen: `{ kind: "collection" | "form" | "page" | "block" | "rule", id, n? }`. */
    this.sel = null;
    /** The page open on the canvas. */
    this.pageId = null;
    this.items = null;
    this.paletteState = { q: "", all: false, kind: null };
    const mode = localStorage.getItem(MODE_KEY);
    this.mode = MODES.includes(mode) ? mode : "pages";
    // Redrawing waits while something is dragged or typed in place (`holdDraw`).
    this.holds = 0;
    this.pending = false;
    // Records the server put into the page were picked for the section, not for here.
    app.store.first = null;
    this.palette = el("aside", { class: "builder-col builder-palette", "aria-label": t("palette") });
    this.main = el("section", { class: "builder-col builder-main", "aria-label": t("structure") });
    this.props = el("aside", { class: "builder-col builder-props", "aria-label": t("properties") });
    this.canvas = new Canvas(this);
    this.tables = new TablesMode(this);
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
    fill(this.app.actions, this.lock?.note(), el("a", { class: "btn", href: `/w/${store.ws.id}/s/${this.id}` }, icon("external"), t("builder_open")));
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
    this.drawMain();
    fill(this.props, drawProps(this));
  }

  /** The mode tabs and the mode's body; a body that stays (the canvas, the scheme) is left in place, since moving a node takes the focus from what is inside it. */
  drawMain() {
    const modeTabs = this.modeTabs();
    const body = this.modeBody();
    if (this.main.childElementCount === 2 && this.main.lastElementChild === body) this.main.firstElementChild.replaceWith(modeTabs);
    else fill(this.main, modeTabs, body);
  }

  modeTabs() {
    const labels = { pages: t("pages"), tables: t("collections"), scheme: t("graph_scheme") };
    return el("div", { class: "builder-modes" }, tabs(MODES.map((id) => ({ id, label: labels[id] })), this.mode, { label: t("structure"), onPick: (id) => this.setMode(id) }));
  }

  modeBody() {
    if (this.mode === "pages") {
      this.canvas.draw();
      return this.canvas.node;
    }
    if (this.mode === "scheme") return later(this, "scheme", () => import("./scheme.js"), (m) => m.drawScheme(this));
    this.tables.draw();
    return this.tables.node;
  }

  setMode(mode) {
    if (mode === this.mode) return;
    this.mode = mode;
    localStorage.setItem(MODE_KEY, mode);
    const s = this.sel;
    if (mode === "pages" && s && s.kind !== "page" && s.kind !== "block") this.sel = null;
    // A table block chosen on the canvas stands for its table among the tables.
    if (mode !== "pages" && s && (s.kind === "page" || s.kind === "block")) {
      const block = s.kind === "block" ? this.store.pages.get(s.id)?.blocks[s.n] : null;
      this.sel = block?.collection ? { kind: "collection", id: block.collection } : null;
    }
    this.draw();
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

  /**
   * A palette card starts to be dragged: a process, an action or a rule can go only onto
   * the tables, so they are shown; there, what it fits is lit. Returns the payload.
   */
  dragStarted(p) {
    if (TABLE_KINDS.has(p.item?.kind) && this.mode !== "tables") {
      this.mode = "tables";
      localStorage.setItem(MODE_KEY, this.mode);
      this.pending = true;
      this.drawMain();
    }
    if (this.mode === "tables") this.tables.mark(p);
    return p;
  }

  /** A drag ended: what changed while it went on is drawn now. */
  dragEnded() {
    this.tables.unmark();
    if (this.pending) this.draw();
  }

  /** Is the chosen item still there (not archived by someone meanwhile)? */
  exists(sel) {
    if (!sel) return false;
    const { store } = this;
    if (sel.kind === "collection") return store.collections.get(sel.id)?.section_id === this.id;
    if (sel.kind === "form") return store.forms.has(sel.id);
    if (sel.kind === "rule") return store.rules?.get(sel.id)?.section_id === this.id;
    const page = store.pages.get(sel.id);
    if (page?.section_id !== this.id || page.archived_at) return false;
    return sel.kind === "page" || sel.n < page.blocks.length;
  }

  select(sel) {
    this.sel = sel;
    if (sel && (sel.kind === "page" || sel.kind === "block")) this.pageId = sel.id;
    this.draw();
  }

  /** The page open on the canvas: the one last opened, or the section's first. */
  currentPage() {
    const pages = this.store.pagesIn(this.id);
    const page = pages.find((p) => p.id === this.pageId) ?? pages[0] ?? null;
    this.pageId = page?.id ?? null;
    return page;
  }

  showPage(id) {
    this.select({ kind: "page", id });
  }

  /** The page of the chosen page or block. */
  page() {
    const s = this.sel;
    return s && (s.kind === "page" || s.kind === "block") ? this.store.pages.get(s.id) : null;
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

  async pickCollection(ids) {
    const options = ids.map((id) => this.store.collections.get(id)).filter(Boolean).map((c) => ({ id: c.id, label: c.name, hint: title(this.store.schemaOf(c)?.title) }));
    const choice = new Select({ options, value: options[0]?.id ?? null, label: t("collection"), allowClear: false });
    const ok = await openDialog({
      title: t("block_collection"),
      body: el("label", { class: "field" }, el("span", { class: "field-label" }, t("collection")), choice.node),
      actions: [{ label: t("cancel") }, { label: t("apply"), primary: true, run: () => true }],
    });
    return ok ? choice.value : null;
  }

  destroy() {
    this.off.forEach((f) => f());
    this.lock.destroy();
  }
}
