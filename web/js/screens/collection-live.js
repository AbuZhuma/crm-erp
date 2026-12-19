// Records of a collection view as they change: the table or cards follow every change
// announced on the store, own ones and those that came in real time.
//
// - A changed row is replaced in place; an older copy than the one shown is ignored.
// - A deleted row goes away.
// - New records of other people are not pushed under the cursor: a strip above the
//   rows counts them, and "Show" reads the first page again.

import { debounce, el } from "../core/dom.js";
import { t } from "../core/i18n.js";

const FRESH_FOR = new Set(["create", "restore"]);

export class LiveRows {
  /** `view`: the collection view (its `id`, `table`, `load()`). */
  constructor(view) {
    this.view = view;
    this.fresh = new Set();
    // A burst of changes is counted once.
    this.recount = debounce(() => view.recount(), 400);
    this.text = el("span", {});
    this.node = el("div", { class: "cv-fresh", hidden: true, role: "status" }, this.text, el("button", { type: "button", class: "btn btn-small", onclick: () => view.load() }, t("new_records_show")));
    const { store } = view.app;
    this.off = [
      store.on("record", (r, info) => this.changed(r, info)),
      store.on("record-gone", (r) => this.gone(r)),
      // Rows someone else is editing are grey and not editable in place.
      store.on("locks", () => this.table.draw()),
    ];
  }

  get table() {
    return this.view.table;
  }

  changed(r, info) {
    if (r.collection_id !== this.view.id) return;
    const shown = this.table.rows.find((x) => x.id === r.id);
    if (shown && shown.revision > r.revision) return;
    if (r.deleted_at) {
      this.fresh.delete(r.id);
      this.drawFresh();
      if (shown) this.table.removeRows([r.id]);
      this.recount();
      return;
    }
    if (shown) return this.table.updateRow(r);
    if (!info?.live || info.own) {
      this.table.prependRow(r);
      return this.recount();
    }
    if (FRESH_FOR.has(info.op)) {
      this.fresh.add(r.id);
      this.drawFresh();
      this.recount();
    }
  }

  gone(r) {
    if (r.collection_id && r.collection_id !== this.view.id) return;
    this.fresh.delete(r.id);
    this.drawFresh();
    this.table.removeRows([r.id]);
    this.recount();
  }

  /** The rows were read again: nothing is waiting any more. */
  reset() {
    this.fresh.clear();
    this.drawFresh();
  }

  drawFresh() {
    this.node.hidden = this.fresh.size === 0;
    this.text.textContent = t("new_records_n", { n: this.fresh.size });
  }

  destroy() {
    this.off.forEach((f) => f());
  }
}
