// A record on a page of its own (docs/081): on the left its notebook, large and written at
// once; on the right its other fields to read and the records that refer to it. "Edit"
// opens the usual form in the panel; the page follows every change of the record.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { menuButton } from "../ui/menu.js";
import { icon } from "../ui/icon.js";
import { deleteRecords } from "./record-actions.js";
import { Notebook } from "./notebook.js";
import { fieldList, related } from "./record-page-side.js";
import { recordName } from "./record-link.js";
import { lessonButtons, lessonItems } from "./record-lesson.js";

export class RecordPage {
  constructor(app, params) {
    this.app = app;
    this.id = params.record;
    this.section = params.section;
    this.record = null;
    this.notebook = null;
    this.node = el("div", { class: "record-page" }, el("p", { class: "text-muted page-loading" }, t("loading")));
    fill(app.body, this.node);
    app.setTitle(t("record"));
    const { store } = app;
    this.off = [
      store.on("record", (r) => r.id === this.id && this.changed(r)),
      store.on("record-gone", (r) => r.id === this.id && this.gone()),
      store.on("rights", () => this.record && !this.notebook?.busy && this.draw()),
      store.on("stopwatch-here", () => this.record && this.actions()),
    ];
    this.leaving = (e) => {
      if (!this.notebook?.busy) return;
      this.notebook.flush();
      e.preventDefault();
    };
    addEventListener("beforeunload", this.leaving);
    this.load();
  }

  same(params) {
    return params.record === this.id;
  }

  update() {}

  get store() {
    return this.app.store;
  }

  async load() {
    try {
      // Without a connection the copy on this device, if the record is kept there.
      const r = await api.get(this.store.path(`/records/${this.id}`)).catch(async (e) => (e.status === 0 && (await this.app.copies?.get(this.id))) || Promise.reject(e));
      this.record = r;
      this.draw();
    } catch (e) {
      fill(this.node, el("p", { class: "message message-error" }, errorText(e)));
    }
  }

  can(atom) {
    return this.store.canCollection(atom, this.record.collection_id) && !this.store.archived;
  }

  /** Back where the person came from; opened from outside, to the record's section. */
  back() {
    if (this.app.router.moved) history.back();
    else this.app.router.go(`/w/${this.store.ws.id}/s/${this.section}`);
  }

  async history() {
    const { panel } = this.app;
    await panel.open(this.record.collection_id, this.id);
    if (panel.record?.id !== this.id) return;
    panel.tab = "history";
    panel.draw();
  }

  menu() {
    const r = this.record;
    const items = [...lessonItems(this.app, r), { label: t("tab_history"), run: () => this.history() }];
    if (!r.deleted_at && this.can("records.delete")) items.push({ label: t("delete"), danger: true, run: () => deleteRecords(this.app, [r]) });
    return menuButton(t("actions"), () => items);
  }

  actions() {
    const r = this.record;
    const edit = !r.deleted_at && this.can("records.update") ? el("button", { type: "button", class: "btn btn-icon", title: t("edit"), "aria-label": t("edit"), onclick: () => this.app.panel.open(r.collection_id, r.id) }, icon("edit")) : null;
    fill(this.app.actions, lessonButtons(this.app, r), edit, this.menu());
  }

  draw() {
    const { store, app } = this;
    const r = this.record;
    const collId = r.collection_id;
    const fields = store.fieldsOf(collId);
    const book = fields.find((f) => f.notebook && f.type === "core.long_text");
    const name = recordName(store, r);
    app.setTitle(name.text);
    this.actions();
    const writable = !r.deleted_at && this.can("records.update") && !store.lockedByOther("record", r.id) && Boolean(book?.write);
    this.notebook = book ? new Notebook(app, r, book, writable && store.stateLets(collId, r, book)) : null;
    // Without a notebook the long texts take its place, to read.
    const long = book ? [] : fields.filter((f) => f.type === "core.long_text" && !f.reading && r[f.source]?.[f.id]);
    const skip = new Set([...name.fields, book?.id, ...long.map((f) => f.id)].filter(Boolean));
    const backButton = el("button", { type: "button", class: "btn btn-ghost btn-small record-page-back", onclick: () => this.back() }, icon("chevron-left"), t("back"));
    const main = this.notebook
      ? el("section", { class: "record-page-main" }, el("h2", { class: "record-side-title" }, title(book.title)), this.notebook.node)
      : el("section", { class: "record-page-main record-page-texts" }, long.length ? long.map((f) => [el("h2", { class: "record-side-title" }, title(f.title)), el("p", { class: "record-side-long" }, r[f.source][f.id])]) : el("p", { class: "message message-info" }, t("record_page_no_notebook")));
    const linked = related(app, r);
    const side = el(
      "aside",
      { class: "record-page-side" },
      r.deleted_at ? el("p", { class: "message message-warning" }, t("record_in_trash")) : null,
      fieldList(app, r, fields, skip),
      linked ? el("h3", { class: "record-side-title" }, t("record_page_related")) : null,
      linked,
    );
    fill(this.node, el("div", { class: "record-page-bar" }, backButton, el("span", { class: "text-muted" }, store.collections.get(collId)?.name ?? "")), el("div", { class: "record-page-grid" }, main, side));
  }

  /** Saved here, in the panel or by someone else: the notebook keeps what is being typed. */
  changed(r) {
    if (!this.record || r.revision < this.record.revision) return;
    this.record = r;
    if (this.notebook?.busy) return this.notebook.changed(r);
    const typing = this.notebook && document.activeElement === this.notebook.area;
    if (typing) {
      this.notebook.changed(r);
      return;
    }
    this.draw();
  }

  gone() {
    fill(this.node, el("p", { class: "message message-warning" }, t("record_in_trash")));
    fill(this.app.actions);
  }

  destroy() {
    this.off.forEach((f) => f());
    removeEventListener("beforeunload", this.leaving);
    if (this.notebook?.busy) this.notebook.flush();
    this.app.panel.close({ ask: false });
  }
}
