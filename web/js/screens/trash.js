// The trash: deleted records of every collection the caller reads, and archived sections
// and collections, each with "Restore". Nothing is ever removed for good from here.

import * as api from "../core/api.js";
import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime } from "../core/format.js";
import { toast } from "../ui/toast.js";
import { restoreRecords } from "./record-actions.js";

const LIMIT = 100;

export class trashScreen {
  constructor(app) {
    this.app = app;
    app.setTitle(t("trash"));
    this.node = el("div", { class: "trash" }, el("p", { class: "text-muted" }, t("loading")));
    fill(app.body, this.node);
    this.off = app.store.on("record", () => this.load());
    this.load();
  }

  same() {
    return true;
  }

  update() {}

  get store() {
    return this.app.store;
  }

  async load() {
    const parts = await Promise.all([this.archived(), ...[...this.store.collections.values()].filter((c) => this.store.canCollection("records.read", c.id)).map((c) => this.deleted(c))]);
    const shown = parts.filter(Boolean);
    fill(this.node, shown.length ? shown : el("div", { class: "empty-state" }, el("h2", {}, t("trash_empty")), el("p", { class: "text-muted" }, t("trash_empty_text"))));
  }

  at(iso) {
    const { lang, tz } = this.app.ctx;
    return formatDateTime(iso, lang, tz);
  }

  block(heading, rows) {
    return el("section", { class: "trash-block" }, el("h2", { class: "trash-title" }, heading), el("table", { class: "table" }, el("tbody", {}, rows)));
  }

  restoreButton(run) {
    return el("button", { type: "button", class: "btn", onclick: run }, t("restore"));
  }

  /** Deleted records of one collection, newest deletions first. */
  async deleted(c) {
    let page;
    try {
      page = await api.get(this.store.path(`/collections/${c.id}/records`), [["deleted", "only"], ["sort", "-updated_at"], ["limit", String(LIMIT)]]);
    } catch {
      return null;
    }
    if (!page.items.length) return null;
    const tf = this.store.titleField(c.id);
    const canRestore = this.store.canCollection("records.restore", c.id) && !this.store.archived;
    const section = this.store.sections.get(c.section_id)?.name;
    const rows = page.items.map((r) =>
      el(
        "tr",
        {},
        el("td", {}, (tf && r[tf.source]?.[tf.id]) || r.id.slice(0, 8)),
        el("td", { class: "text-muted" }, t("deleted_at", { at: this.at(r.deleted_at), who: this.store.memberName(r.updated_by) })),
        el("td", { class: "table-actions" }, canRestore ? this.restoreButton(() => restoreRecords(this.app, [r])) : null),
      ),
    );
    if (page.next_cursor) rows.push(el("tr", {}, el("td", { colspan: "3", class: "text-muted" }, t("trash_more", { n: LIMIT }))));
    return this.block(section ? `${section} · ${c.name}` : c.name, rows);
  }

  /** Archived sections and collections, for those who configure them. */
  async archived() {
    const { store } = this;
    let sections;
    let collections;
    try {
      [sections, collections] = await Promise.all([api.get(store.path("/sections")), api.get(store.path("/collections"))]);
    } catch (e) {
      return el("p", { class: "message message-error" }, errorText(e));
    }
    const rows = [];
    const restore = (kind, id) => async () => {
      try {
        const item = await api.post(store.path(`/${kind}/${id}/restore`), {});
        if (kind === "sections") store.putSection(item);
        else store.putCollection(item);
        await store.refreshRights();
        toast(t("restored_n", { n: 1 }), { kind: "success" });
        this.load();
      } catch (e) {
        toast(errorText(e), { kind: "error" });
      }
    };
    const may = (id) => store.mine.owner || store.canSection("section.configure", id) || store.canWorkspace("section.configure");
    for (const s of sections.filter((x) => x.archived_at)) {
      rows.push(el("tr", {}, el("td", {}, `${t("section")}: ${s.name}`), el("td", { class: "text-muted" }, this.at(s.archived_at)), el("td", { class: "table-actions" }, may(s.id) && !store.archived ? this.restoreButton(restore("sections", s.id)) : null)));
    }
    for (const c of collections.filter((x) => x.archived_at)) {
      rows.push(el("tr", {}, el("td", {}, `${t("collection")}: ${c.name}`), el("td", { class: "text-muted" }, this.at(c.archived_at)), el("td", { class: "table-actions" }, may(c.section_id) && !store.archived ? this.restoreButton(restore("collections", c.id)) : null)));
    }
    return rows.length ? this.block(t("trash_archived"), rows) : null;
  }

  destroy() {
    this.off();
  }
}
