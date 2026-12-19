// The builder of a section (`/w/{ws}/s/{section}/build`): three columns, as in docs/004.
// Left, the details of the packages that fit the section (the server decides what fits);
// middle, the section's collections with their own forms and its pages with their blocks;
// right, the settings of what is chosen. Every change is a command and is saved at once.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { nameDialog } from "../workspace-dialogs.js";
import { drawCatalog } from "./catalog.js";
import { drawStructure } from "./structure.js";
import { drawProps } from "./props.js";
import { createPage, setBlock } from "./ops.js";
import { BuilderLock } from "./lock.js";
import { toast } from "../../ui/toast.js";

export class BuilderScreen {
  constructor(app, params) {
    this.app = app;
    this.id = params.section;
    /** What is chosen: `{ kind: "collection" | "form" | "page" | "block" | "rule", id, n? }`. */
    this.sel = null;
    this.items = null;
    this.catalogState = { q: "", all: false };
    /** The middle column as a list or as a scheme with lines. */
    this.structureMode = "list";
    // Records the server put into the page were picked for the section, not for here.
    app.store.first = null;
    this.catalog = el("aside", { class: "builder-col builder-catalog", "aria-label": t("catalog") });
    this.structure = el("section", { class: "builder-col builder-structure", "aria-label": t("structure") });
    this.props = el("aside", { class: "builder-col builder-props", "aria-label": t("properties") });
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
    fill(this.app.actions, this.lock?.note(), el("a", { class: "btn", href: `/w/${store.ws.id}/s/${this.id}` }, t("builder_open")));
    if (!this.catalog.isConnected) fill(this.app.body, el("div", { class: "builder" }, this.catalog, this.structure, this.props));
    if (!this.exists(this.sel)) this.sel = null;
    this.draw();
  }

  draw() {
    // Read only while someone else sets the section up: seen, not touched.
    const busy = Boolean(this.lock?.other);
    for (const col of [this.catalog, this.structure, this.props]) col.inert = busy;
    this.structure.classList.toggle("is-scheme", this.structureMode === "scheme");
    this.structure.parentElement?.classList.toggle("is-scheme", this.structureMode === "scheme");
    fill(this.catalog, drawCatalog(this));
    fill(this.structure, drawStructure(this));
    fill(this.props, drawProps(this));
  }

  /** Is the chosen item still there (not archived by someone meanwhile)? */
  exists(sel) {
    if (!sel) return false;
    const { store } = this;
    if (sel.kind === "collection") return store.collections.get(sel.id)?.section_id === this.id;
    if (sel.kind === "form") return store.forms.has(sel.id);
    if (sel.kind === "rule") return store.rules?.get(sel.id)?.section_id === this.id;
    const page = store.pages.get(sel.id);
    if (page?.section_id !== this.id) return false;
    return sel.kind === "page" || sel.n < page.blocks.length;
  }

  select(sel) {
    this.sel = sel;
    this.draw();
  }

  /** The page changes go to: the chosen one, or the page of the chosen block. */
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
    if (this.section) fill(this.catalog, drawCatalog(this));
  }

  addPage() {
    return nameDialog(t("page_new"), "", async (name) => {
      const p = await createPage(this.store, this.id, name);
      if (p) this.select({ kind: "page", id: p.id });
    });
  }

  /**
   * Put a view on the chosen page (a new page when none is chosen), over a collection of
   * the section it fits; with several such collections the person picks one.
   */
  async addView(item) {
    const collId = item.collections.length === 1 ? item.collections[0] : await this.pickCollection(item.collections);
    if (!collId) return;
    const block = { view: item.id, collection: collId };
    let page = this.page() ?? this.store.pagesIn(this.id)[0];
    if (page) page = await setBlock(this.store, page, page.blocks.length, block);
    else page = await createPage(this.store, this.id, t("page_main"), [block]);
    if (page) this.select({ kind: "block", id: page.id, n: page.blocks.length - 1 });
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

  /** Show the chosen block's records with a package form. */
  async useForm(formId) {
    const page = this.page();
    if (this.sel?.kind !== "block" || !page) return;
    const n = this.sel.n;
    await setBlock(this.store, page, n, { ...page.blocks[n], form: formId });
  }

  destroy() {
    this.off.forEach((f) => f());
    this.lock.destroy();
  }
}
