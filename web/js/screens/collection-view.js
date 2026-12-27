// One collection as a table or as cards: search, filters, columns, sort, pages loaded
// while scrolling, selection actions, editing in cells. On a page the block gives the
// view's starting columns and sort and its fixed filters; what a person set up on top
// is remembered per place (table-state.js).

import * as api from "../core/api.js";
import { el, fill, debounce } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDateTime, formatInteger } from "../core/format.js";
import { formatValue, typeOf } from "../fields/index.js";
import { DataTable } from "../ui/table/table.js";
import { CardGrid } from "../ui/cards.js";
import { menuButton, openMenu } from "../ui/menu.js";
import { icon } from "../ui/icon.js";
import { emptyState } from "../ui/empty.js";
import { toast } from "../ui/toast.js";
import { exportItems } from "./export.js";
import { FIT_TITLE_MAX, META, columnField, fitWidth, isDefault, loadState, nextSort, resetState, saveState, shrinkWidest } from "./table-state.js";
import { filterButton, listParams } from "./filters.js";
import { openColumns } from "./columns.js";
import { editCell } from "./cell-edit.js";
import { deleteRecords, reassignRecords } from "./record-actions.js";
import { LiveRows } from "./collection-live.js";
import { localPage, rowMarks } from "./collection-local.js";
import { stepsMenu } from "./process-actions.js";
import { actionsMenu, tableActions } from "./actions.js";

const PAGE = 100;

export class CollectionView {
  /**
   * `onOpen(record, field)`: a row was opened, at the field of the clicked column if any; `onNew()`: "+ record" was pressed. A block of a
   * page also gives `key` (where the setup is kept), `kind` ("core.table" or
   * "core.cards"), `base` (`{ columns, sort }` to start from), `fixed` filters, `badge`
   * `exportFormat` (the block's own CSV format) and `first` (`<page>:<n>`, to use the
   * records the server put into the page).
   */
  constructor(app, collId, { onOpen, onNew, key = `table:${collId}`, kind = "core.table", base = {}, fixed = [], badge = null, first = null, exportFormat = null }) {
    this.app = app;
    this.exportFormat = exportFormat;
    this.id = collId;
    this.onNew = onNew;
    this.key = key;
    this.kind = kind;
    this.base = base;
    this.fixed = fixed;
    this.badge = badge;
    this.firstKey = first;
    this.seq = 0;
    this.cursor = null;
    // Widths from the first rows, for columns whose width the person has not set.
    this.fit = null;
    const label = app.store.collections.get(collId)?.name;
    const shared = { label, onOpen: (row, col) => onOpen(row, columnField(col)), loadMore: () => this.loadMore(), rowClass: (row) => rowMarks(this, row) };
    this.table =
      kind === "core.cards"
        ? new CardGrid(shared)
        : new DataTable({
            ...shared,
            onEdit: (row, col, slot, done) => editCell(app, row, col.field, slot, done),
            onSort: (id) => this.sortBy(id),
            onResize: (id, width) => this.resize(id, width),
            onSelect: (ids) => this.drawSelection(ids),
            onHeaderMenu: (col, anchor) => col.field && openMenu(anchor, [{ label: t("explain_field"), run: () => this.explainField(col.field) }]),
          });
    this.search = el("input", { class: "input cv-search", type: "search", placeholder: t("search"), "aria-label": t("search"), oninput: debounce(() => this.setState({ q: this.search.value }), 300) });
    this.filterButton = filterButton((anchor) => this.openFilter(anchor));
    this.count = el("span", { class: "cv-count text-muted", "aria-live": "polite" });
    this.selection = el("div", { class: "cv-selection", hidden: true });
    this.right = el("div", { class: "cv-tools" });
    this.live = new LiveRows(this);
    this.node = el("div", { class: "cv" }, el("div", { class: "cv-bar" }, this.search, this.filterButton.node, this.selection, el("span", { class: "cv-spacer" }), this.count, this.right), this.live.node, this.table.node);
    const { store } = app;
    this.off = [
      // Without a collection: all were read again (a change that came in real time).
      store.on("collections", (c) => (!c || c.id === this.id) && store.collections.has(this.id) && this.rebuild()),
      store.on("mine", () => this.rebuild()),
      store.on("rights", () => this.load()),
      // Its values were rewritten, as by a new type of a field (docs/056).
      store.on("reload", (id) => id === this.id && this.load()),
      store.on("outbox", () => this.table.draw()),
    ];
    this.rebuild();
    this.load();
    app.copies?.keep(collId);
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
    this.state = loadState(this.key, this.fields, this.base);
    this.search.value = this.state.q;
    this.drawColumns();
    this.drawFilter();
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
        cols.push({ id: c.id, label: t(meta.label), width: this.widthOf(c), sortable: Boolean(meta.sort), sort: meta.sort && sortOf(meta.sort), render: (row, cell) => this.renderMeta(meta, row, cell) });
        continue;
      }
      const field = this.fields.find((f) => f.id === c.id);
      if (!field) continue;
      const type = typeOf(field.type);
      cols.push({
        id: field.id,
        field,
        badge: field.id === this.badge,
        label: title(field.title),
        width: this.widthOf(c),
        align: type.align,
        sortable: field.ops.length > 0,
        sort: sortOf(field.id),
        editable: (row) => field.write && Boolean(type.editor) && this.can("records.update") && !row.deleted_at && !this.store.lockedByOther("record", row.id) && this.store.stateLets(this.id, row, field),
        render: (row, cell) => this.renderValue(field, type, row, cell),
      });
    }
    // A card's badge shows even when its column is hidden.
    const badge = this.fields.find((f) => f.id === this.badge);
    if (badge && !cols.some((c) => c.badge)) cols.push({ id: badge.id, badge: true, label: title(badge.title), render: (row, cell) => this.renderValue(badge, typeOf(badge.type), row, cell) });
    this.table.setColumns(cols);
  }

  widthOf(c, fit = this.fit) {
    return c.set ? c.width : (fit?.get(c.id) ?? c.width);
  }

  /** Widths of the shown field columns from the first rows: once, so they do not jump. */
  fitColumns(rows) {
    const { ctx } = this.app;
    const titleId = this.store.titleField(this.id)?.id;
    const fit = new Map();
    for (const c of this.state.columns) {
      const field = this.fields.find((f) => f.id === c.id);
      const type = field && typeOf(field.type);
      if (!field || type.async) continue;
      const texts = rows.map((r) => {
        const v = r[field.source]?.[field.id];
        return type.short && v ? type.short(v) : formatValue(field, v, ctx);
      });
      fit.set(c.id, fitWidth(title(field.title), texts, { max: field.id === titleId ? FIT_TITLE_MAX : undefined, badge: Boolean(type.badge) }));
    }
    this.fit = fit;
    this.drawColumns();
    this.fitRoom(fit);
  }

  /** The widest columns give way if the rest would not fit: once the table is on screen. */
  fitRoom(fit, tries = 2) {
    // The box column and the scrollbar take their part of the width.
    const room = this.table.node.clientWidth - 36 - 16;
    if (room <= 0) return tries && requestAnimationFrame(() => this.fitRoom(fit, tries - 1));
    const shown = this.state.columns.filter((c) => !c.hidden).map((c) => c.id);
    const sizes = new Map(shown.map((id) => [id, this.widthOf(this.state.columns.find((c) => c.id === id), fit)]));
    this.fit = new Map([...fit, ...shrinkWidest(sizes, shown, room)]);
    this.drawColumns();
  }

  renderValue(field, type, row, cell) {
    const v = row[field.source]?.[field.id];
    if (v === null || v === undefined || v === "") return;
    const ctx = this.app.ctx;
    if (type.async) {
      cell.textContent = "…";
      type.async(v, ctx).then((s) => (cell.textContent = s));
    } else if (type.cell) cell.append(type.cell(v, field, ctx));
    else if (type.badge) cell.append(el("span", { class: `badge badge-${v}` }, formatValue(field, v, ctx)));
    else cell.textContent = formatValue(field, v, ctx);
  }

  renderMeta(meta, row, cell) {
    const { lang, tz } = this.app.ctx;
    cell.textContent = meta.key === "owner" ? this.store.memberName(row.owner) : formatDateTime(row[meta.key], lang, tz);
  }

  drawFilter() {
    this.filterButton.set(this.state.filters.length);
  }

  /** The panel's module comes on the first click: most visits never filter. */
  async openFilter(anchor) {
    if (anchor.getAttribute("aria-expanded") === "true") return this.filterPop?.close();
    try {
      const { openFilterPanel } = await import("./filter-panel.js");
      this.filterPop = openFilterPanel(anchor, { fields: this.fields, fixed: this.fixed, filters: this.state.filters, ctx: this.app.ctx, onChange: (filters) => this.setState({ filters }) });
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }

  drawTools() {
    const cards = this.kind === "core.cards";
    fill(
      this.right,
      el("button", { type: "button", class: "btn btn-ghost", "aria-haspopup": "dialog", onclick: (e) => openColumns(e.currentTarget, this.state.columns, (id) => this.labelOf(id), (columns) => this.setState({ columns }, false)) }, icon("columns"), cards ? t("card_fields") : t("columns")),
      cards ? menuButton(t("sort_by"), () => this.sortMenu(), "btn btn-ghost cv-sort", [icon("sort"), t("sort_by")]) : null,
      menuButton(t("view_more"), () => [{ label: t("view_reset"), run: () => this.reset() }, ...exportItems(this)]),
      ...tableActions(this.app, this.id),
      this.can("records.create") ? el("button", { type: "button", class: "btn btn-primary", title: `${t("record_new")} (N)`, onclick: () => this.onNew() }, icon("plus"), t("record")) : null,
    );
  }

  /** What an empty table says: nothing made yet, or nothing fits what is asked. */
  emptyNote(filtered) {
    if (filtered) {
      const own = this.state.filters.length || this.state.q.trim();
      const clear = own ? el("button", { type: "button", class: "btn", onclick: () => ((this.search.value = ""), this.setState({ q: "", filters: [] })) }, t("filters_clear")) : null;
      return emptyState({ icon: "search", title: t("nothing_found"), text: own ? t("nothing_found_text") : null, actions: [clear] });
    }
    const add = this.can("records.create") ? el("button", { type: "button", class: "btn", onclick: () => this.onNew() }, icon("plus"), t("record_new")) : null;
    return emptyState({ icon: "table", title: t("records_none"), text: t("records_none_text"), actions: [add] });
  }

  /** Cards have no header to click: sort is chosen from a menu. */
  sortMenu() {
    const options = [...this.fields.filter((f) => f.ops.length).map((f) => ({ key: f.id, label: title(f.title) })), ...META.filter((m) => m.sort).map((m) => ({ key: m.sort, label: t(m.label) }))];
    const mark = (key) => (this.state.sort === key ? " ↑" : this.state.sort === `-${key}` ? " ↓" : "");
    return options.map((o) => ({ label: `${o.label}${mark(o.key)}`, run: () => this.setState({ sort: nextSort(this.state.sort, o.key) }) }));
  }

  /** Back to the place's own setup: the view's columns and sort, no own filters. */
  reset() {
    resetState(this.key);
    this.rebuild();
    this.load();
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
      stepsMenu(this.app, this.id, rows),
      actionsMenu(this.app, this.id, rows),
      el("button", { type: "button", class: "btn btn-ghost", onclick: () => this.table.selectAll(false) }, t("clear")),
    );
  }

  /** Change the state; `reload` is false for changes that do not touch the rows. */
  setState(patch, reload = true) {
    this.state = { ...this.state, ...patch };
    saveState(this.key, this.state);
    this.drawColumns();
    this.drawFilter();
    if (reload) this.load();
  }

  sortBy(colId) {
    const meta = META.find((m) => m.id === colId);
    const key = meta ? meta.sort : colId;
    if (key) this.setState({ sort: nextSort(this.state.sort, key) });
  }

  resize(id, width) {
    this.setState({ columns: this.state.columns.map((c) => (c.id === id ? { ...c, width, set: true } : c)) }, false);
  }

  params() {
    return listParams(this.state, this.store.titleField(this.id), this.fixed);
  }

  /** The first page; the page the server put into the HTML is used once if it fits. */
  async load() {
    const seq = ++this.seq;
    this.live.reset();
    const first = this.store.first;
    let page;
    if (first?.collection === this.id && (first.block ?? null) === this.firstKey && isDefault(this.state, this.base)) {
      this.store.first = null;
      page = first.page;
    } else {
      this.store.first = null;
      try {
        page = await api.get(this.store.path(`/collections/${this.id}/records`), [...this.params(), ["limit", String(PAGE)]]);
      } catch (e) {
        // Without a connection the copy on the device answers, if there is one.
        page = e.status === 0 ? await localPage(this) : null;
        if (seq !== this.seq) return;
        if (!page) return this.table.setRows([], false, e.status === 0 ? t("offline_not_kept") : errorText(e));
      }
    }
    if (seq !== this.seq) return;
    this.cursor = page.next_cursor;
    if (!this.fit && page.items.length) this.fitColumns(page.items);
    const filtered = this.state.filters.length || this.state.q.trim() || this.fixed.length;
    this.table.setRows(page.items, Boolean(page.next_cursor), page.items.length ? null : this.emptyNote(filtered));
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
    await this.recount(seq);
  }

  /** Ask the server how many rows match now: also after rows changed in real time. */
  async recount(seq = this.seq) {
    try {
      const r = await api.get(this.store.path(`/collections/${this.id}/records`), [...this.params(), ["limit", "1"], ["count", "true"]]);
      if (seq === this.seq) this.count.textContent = t("records_n", { n: formatInteger(r.count, this.app.ctx.lang) });
    } catch (e) {
      // The count is a hint. Without a connection, the rows shown are all there are.
      if (e.status === 0 && !this.cursor && seq === this.seq) this.count.textContent = t("records_n", { n: formatInteger(this.table.rows.length, this.app.ctx.lang) });
    }
  }

  /** Why the person may or may not change a field here (right click on its header). */
  explainField(field) {
    const scope = `field:${this.id}:${field.id}`;
    this.app.router.go(`/w/${this.store.ws.id}/access/explain?permission=field.write&scope=${encodeURIComponent(scope)}`);
  }

  /** The record shown in the panel is marked in the table. */
  markOpen(id) {
    this.openId = id;
    this.table.draw();
  }

  focus() {
    if (this.table.focus) this.table.focus();
    else this.table.node.focus();
  }

  destroy() {
    this.off.forEach((f) => f());
    this.live.destroy();
    this.table.destroy?.();
  }
}
