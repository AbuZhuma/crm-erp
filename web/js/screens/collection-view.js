// One collection as a table: search, filters, columns, sort, pages loaded while
// scrolling, selection actions, editing in cells. What a person set up is remembered per
// collection (table-state.js).

import * as api from "../core/api.js";
import { el, fill, debounce } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime, formatInteger } from "../core/format.js";
import { formatValue, typeOf } from "../fields/index.js";
import { DataTable } from "../ui/table/table.js";
import { toast } from "../ui/toast.js";
import { META, isDefault, loadState, nextSort, saveState } from "./table-state.js";
import { askFilter, filterChips, listParams } from "./filters.js";
import { openColumns } from "./columns.js";
import { editCell } from "./cell-edit.js";
import { deleteRecords, reassignRecords } from "./record-actions.js";

const PAGE = 100;

export class CollectionView {
  /** `onOpen(record)`: a row was opened; `onNew()`: "+ record" was pressed. */
  constructor(app, collId, { onOpen, onNew }) {
    this.app = app;
    this.id = collId;
    this.onNew = onNew;
    this.seq = 0;
    this.cursor = null;
    this.table = new DataTable({
      label: app.store.collections.get(collId)?.name,
      onOpen: (row) => onOpen(row),
      onEdit: (row, col, slot, done) => editCell(app, row, col.field, slot, done),
      onSort: (id) => this.sortBy(id),
      onResize: (id, width) => this.resize(id, width),
      onSelect: (ids) => this.drawSelection(ids),
      loadMore: () => this.loadMore(),
      rowClass: (row) => (row.id === this.openId ? "is-open" : ""),
    });
    this.search = el("input", { class: "input cv-search", type: "search", placeholder: t("search"), "aria-label": t("search"), oninput: debounce(() => this.setState({ q: this.search.value }), 300) });
    this.chips = el("div", { class: "cv-chips" });
    this.count = el("span", { class: "cv-count text-muted", "aria-live": "polite" });
    this.selection = el("div", { class: "cv-selection", hidden: true });
    this.right = el("div", { class: "cv-tools" });
    this.node = el("div", { class: "cv" }, el("div", { class: "cv-bar" }, this.search, el("button", { type: "button", class: "btn", onclick: () => this.addFilter() }, `+ ${t("filter")}`), this.chips, this.selection, el("span", { class: "cv-spacer" }), this.count, this.right), this.table.node);
    const { store } = app;
    this.off = [
      store.on("record", (r) => this.onRecord(r)),
      store.on("record-gone", (r) => r.collection_id === this.id && this.table.removeRows([r.id])),
      store.on("collections", (c) => c?.id === this.id && store.collections.has(this.id) && this.rebuild()),
      store.on("mine", () => this.rebuild()),
    ];
    this.rebuild();
    this.load();
  }

  get store() {
    return this.app.store;
  }

  can(atom) {
    return this.store.canCollection(atom, this.id) && !this.store.archived;
  }

  /** Fields, state and columns again: after own fields or rights changed. */
  rebuild() {
    this.fields = this.store.fieldsOf(this.id);
    this.state = loadState(this.id, this.fields);
    this.search.value = this.state.q;
    this.drawColumns();
    this.drawChips();
    this.drawTools();
  }

  labelOf(id) {
    const meta = META.find((m) => m.id === id);
    if (meta) return t(meta.label);
    return title(this.fields.find((f) => f.id === id)?.title) || id;
  }

  drawColumns() {
    const sortOf = (key) => (this.state.sort === key ? "asc" : this.state.sort === `-${key}` ? "desc" : null);
    const cols = [];
    for (const c of this.state.columns) {
      if (c.hidden) continue;
      const meta = META.find((m) => m.id === c.id);
      if (meta) {
        cols.push({ id: c.id, label: t(meta.label), width: c.width, sortable: Boolean(meta.sort), sort: meta.sort && sortOf(meta.sort), render: (row, cell) => this.renderMeta(meta, row, cell) });
        continue;
      }
      const field = this.fields.find((f) => f.id === c.id);
      if (!field) continue;
      const type = typeOf(field.type);
      cols.push({
        id: field.id,
        field,
        label: title(field.title),
        width: c.width,
        align: type.align,
        sortable: field.ops.length > 0,
        sort: sortOf(field.id),
        editable: (row) => field.write && Boolean(type.editor) && this.can("records.update") && !row.deleted_at,
        render: (row, cell) => this.renderValue(field, type, row, cell),
      });
    }
    this.table.setColumns(cols);
  }

  renderValue(field, type, row, cell) {
    const v = row[field.source]?.[field.id];
    if (v === null || v === undefined || v === "") return;
    const ctx = this.app.ctx;
    if (type.async) {
      cell.textContent = "…";
      type.async(v, ctx).then((s) => (cell.textContent = s));
    } else if (type.badge) cell.append(el("span", { class: `badge badge-${v}` }, formatValue(field, v, ctx)));
    else cell.textContent = formatValue(field, v, ctx);
  }

  renderMeta(meta, row, cell) {
    const { lang, tz } = this.app.ctx;
    cell.textContent = meta.key === "owner" ? this.store.memberName(row.owner) : formatDateTime(row[meta.key], lang, tz);
  }

  drawChips() {
    fill(this.chips, filterChips(this.state.filters, this.fields, this.app.ctx, (filters) => this.setState({ filters })));
  }

  drawTools() {
    fill(
      this.right,
      el("button", { type: "button", class: "btn", "aria-haspopup": "dialog", onclick: (e) => openColumns(e.currentTarget, this.state.columns, (id) => this.labelOf(id), (columns) => this.setState({ columns }, false)) }, t("columns")),
      this.can("records.create") ? el("button", { type: "button", class: "btn btn-primary", title: `${t("record_new")} (N)`, onclick: () => this.onNew() }, `+ ${t("record")}`) : null,
    );
  }

  drawSelection(ids) {
    this.selection.hidden = ids.length === 0;
    if (!ids.length) return;
    const rows = () => this.table.rows.filter((r) => this.table.selected.has(r.id));
    fill(
      this.selection,
      el("span", { class: "cv-selected" }, t("selected_n", { n: ids.length })),
      this.can("records.delete") ? el("button", { type: "button", class: "btn btn-danger", onclick: () => deleteRecords(this.app, rows()) }, t("delete")) : null,
      this.can("records.reassign") ? el("button", { type: "button", class: "btn", onclick: () => reassignRecords(this.app, rows()) }, t("reassign")) : null,
      el("button", { type: "button", class: "btn btn-ghost", onclick: () => this.table.selectAll(false) }, t("clear")),
    );
  }

  /** Change the state; `reload` is false for changes that do not touch the rows. */
  setState(patch, reload = true) {
    this.state = { ...this.state, ...patch };
    saveState(this.id, this.state);
    this.drawColumns();
    this.drawChips();
    if (reload) this.load();
  }

  sortBy(colId) {
    const meta = META.find((m) => m.id === colId);
    const key = meta ? meta.sort : colId;
    if (key) this.setState({ sort: nextSort(this.state.sort, key) });
  }

  resize(id, width) {
    this.setState({ columns: this.state.columns.map((c) => (c.id === id ? { ...c, width } : c)) }, false);
  }

  async addFilter() {
    const f = await askFilter(this.fields, this.app.ctx);
    if (f) this.setState({ filters: [...this.state.filters, f] });
  }

  params() {
    return listParams(this.state, this.store.titleField(this.id));
  }

  /** The first page; the page the server put into the HTML is used once if it fits. */
  async load() {
    const seq = ++this.seq;
    const first = this.store.first;
    let page;
    if (first?.collection === this.id && isDefault(this.state)) {
      this.store.first = null;
      page = first.page;
    } else {
      this.store.first = null;
      try {
        page = await api.get(this.store.path(`/collections/${this.id}/records`), [...this.params(), ["limit", String(PAGE)]]);
      } catch (e) {
        if (seq === this.seq) this.table.setRows([], false, errorText(e));
        return;
      }
    }
    if (seq !== this.seq) return;
    this.cursor = page.next_cursor;
    const filtered = this.state.filters.length || this.state.q.trim();
    this.table.setRows(page.items, Boolean(page.next_cursor), filtered ? t("nothing_found") : t("records_none"));
    this.countRows(seq, page);
  }

  async loadMore() {
    if (!this.cursor) return;
    const seq = this.seq;
    try {
      const page = await api.get(this.store.path(`/collections/${this.id}/records`), [...this.params(), ["limit", String(PAGE)], ["cursor", this.cursor]]);
      if (seq !== this.seq) return;
      this.cursor = page.next_cursor;
      this.table.appendRows(page.items, Boolean(page.next_cursor));
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }

  /** How many rows match, asked separately so the first page is not slowed by it. */
  async countRows(seq, page) {
    const { lang } = this.app.ctx;
    if (!page.next_cursor) return (this.count.textContent = t("records_n", { n: formatInteger(page.items.length, lang) }));
    this.count.textContent = "";
    try {
      const r = await api.get(this.store.path(`/collections/${this.id}/records`), [...this.params(), ["limit", "1"], ["count", "true"]]);
      if (seq === this.seq) this.count.textContent = t("records_n", { n: formatInteger(r.count, lang) });
    } catch {
      // The count is a hint; the table works without it.
    }
  }

  onRecord(r) {
    if (r.collection_id !== this.id) return;
    if (r.deleted_at) return this.table.removeRows([r.id]);
    if (this.table.rows.some((x) => x.id === r.id)) this.table.updateRow(r);
    else this.table.prependRow(r);
  }

  /** The record shown in the panel is marked in the table. */
  markOpen(id) {
    this.openId = id;
    this.table.draw();
  }

  focus() {
    this.table.node.focus();
  }

  destroy() {
    this.off.forEach((f) => f());
  }
}
