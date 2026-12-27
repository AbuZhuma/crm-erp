// A widget block of a page (docs/023): its frame and title, and the kind that draws it,
// loaded the first time a page shows one. What it shows is read again when records of
// its tables change — at most once a second, and only while the block is on screen and
// the tab is open; changes seen while hidden are read once it is shown again. The page's
// range of days (docs/027) goes with every question; the server keeps a block's own.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { icon } from "../ui/icon.js";
import { widgetOf } from "../core/blocks.js";

const MIN_GAP = 1000;
const kinds = new Map();

/** The module of a kind, loaded once for every block that shows one. */
function kindModule(store, kind) {
  if (!kinds.has(kind)) {
    const module = store.catalog.widget_kinds.find((k) => k.id === kind)?.module;
    const url = module ? new URL(`../../${module}`, import.meta.url).href : null;
    kinds.set(kind, url ? import(url) : Promise.reject(new Error(`unknown kind ${kind}`)));
  }
  return kinds.get(kind);
}

export class WidgetBlock {
  /**
   * `onOpen(row, collId)`, `onNew(collId)`: what a list does with its records; `range()`:
   * the page's range of days, once `ranged` (a promise) has settled.
   */
  constructor(app, page, n, block, { onOpen, onNew, range = () => null, ranged = null }) {
    this.app = app;
    this.page = page;
    this.n = n;
    this.block = block;
    this.def = widgetOf(app.store, block);
    // A widget that finds its tables itself (no targets) looks at every change.
    const bound = Object.values(block.targets ?? {});
    this.colls = bound.length ? new Set(bound) : null;
    this.cleanups = [];
    this.gones = [];
    this.seq = 0;
    this.last = 0;
    this.visible = false;
    this.dirty = true;
    /** What the kind keeps between drawings, such as "shown as a table". */
    this.state = {};
    this.toolsNode = el("div", { class: "widget-tools" });
    this.body = el("div", { class: "widget-body" }, el("p", { class: "text-muted" }, t("loading")));
    const name = block.title || (this.def ? title(this.def.title) : block.widget);
    // Numbers go to a file (docs/027): metrics, or plan and fact.
    const numbers = Boolean(this.def?.series?.length) || this.def?.widget_kind === "core.task_plan";
    const saveLabel = t("export_block");
    const saveButton = numbers ? el("button", { type: "button", class: "btn btn-ghost btn-icon btn-small widget-save", title: saveLabel, "aria-label": `${saveLabel}: ${name}`, onclick: () => this.save() }, icon("download")) : null;
    this.node = el("section", { class: `widget span-${Math.min(4, Math.max(1, block.width ?? 2))}`, "aria-label": name }, el("header", { class: "widget-head" }, el("h2", { class: "widget-title" }, name), this.toolsNode, saveButton), this.body);
    this.ranged = ranged;
    const url = () => this.app.store.path(`/pages/${this.page.id}/blocks/${this.n}/data`);
    this.view = {
      app,
      def: this.def,
      block,
      page,
      n,
      state: this.state,
      get range() {
        return range();
      },
      today: () => range()?.today ?? null,
      /** The block's data with these query parameters instead of the page's range. */
      data: (params) => api.get(url(), params),
      params: () => range()?.params ?? [],
      open: onOpen,
      add: onNew,
      tools: (...nodes) => this.toolsNode.append(...nodes),
      // The person's own action (a mark, another day): drawn again at once.
      reload: () => ((this.last = 0), this.soon()),
      onDestroy: (fn) => this.cleanups.push(fn),
      // What outlives drawings ends only with the block.
      onGone: (fn) => this.gones.push(fn),
    };
    const { store } = app;
    const touched = (r) => !r.collection_id || !this.colls || this.colls.has(r.collection_id);
    this.off = [store.on("record", (r) => touched(r) && this.soon()), store.on("record-gone", (r) => touched(r) && this.soon()), store.on("mine", () => this.soon())];
    this.onShow = () => this.wake();
    document.addEventListener("visibilitychange", this.onShow);
    this.seen = new IntersectionObserver((list) => {
      this.visible = list.some((e) => e.isIntersecting);
      this.wake();
    });
    this.seen.observe(this.node);
  }

  get shown() {
    return this.visible && document.visibilityState === "visible";
  }

  /** Something it shows may have changed. */
  soon() {
    this.dirty = true;
    this.wake();
  }

  wake() {
    if (!this.dirty || !this.shown || this.timer) return;
    const wait = Math.max(0, this.last + MIN_GAP - Date.now());
    this.timer = setTimeout(() => {
      this.timer = null;
      if (this.shown) this.load();
    }, wait);
  }

  async load() {
    const seq = ++this.seq;
    this.dirty = false;
    this.last = Date.now();
    if (!this.def) return this.say(t("widget_unknown"));
    let kind;
    let data;
    try {
      if (this.ranged) await this.ranged;
      kind = await kindModule(this.app.store, this.def.widget_kind);
      data = kind.load ? await kind.load(this.view) : await this.view.data(this.view.params());
      // What a kind needs besides the data (titles of records) is read before drawing.
      if (kind.ready && seq === this.seq) await kind.ready(this.view, data);
    } catch (e) {
      if (seq !== this.seq) return;
      return this.say(e.status === 403 ? t("widget_denied") : errorText(e));
    }
    if (seq !== this.seq || this.gone) return;
    this.clean();
    fill(this.toolsNode);
    const node = kind.draw(this.view, data);
    // A kind that keeps its node (the report builder) stays in place, focus and all.
    if (this.body.childNodes.length !== 1 || this.body.firstChild !== node) fill(this.body, node);
  }

  /** The block's numbers as CSV, over the page's range. */
  async save() {
    const { save } = await import("../core/download.js");
    await this.ranged;
    save(this.app.store.path(`/pages/${this.page.id}/blocks/${this.n}/export`), { params: this.view.params(), fallback: "block.csv" });
  }

  say(text) {
    this.clean();
    fill(this.toolsNode);
    fill(this.body, el("p", { class: "text-muted widget-error" }, text));
  }

  /** What the last drawing set up (an observer of its size) ends. */
  clean() {
    for (const fn of this.cleanups.splice(0)) fn();
  }

  destroy() {
    this.gone = true;
    clearTimeout(this.timer);
    this.off.forEach((f) => f());
    document.removeEventListener("visibilitychange", this.onShow);
    this.seen.disconnect();
    this.clean();
    for (const fn of this.gones.splice(0)) fn();
  }
}
