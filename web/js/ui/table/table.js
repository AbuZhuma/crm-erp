// The data table: tens of thousands of rows drawn a screen at a time, a sticky header
// and first column, row selection, keyboard moves between cells, editing in a cell.
//
// Columns: `{ id, label, width, align?, sortable?, sort?, editable?, render(row, cell) }`.
// `render` puts the cell's content into `cell` (text or nodes).

import { el, rafThrottle } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { header } from "./header.js";
import { nearEnd, scrollFor, visibleRange } from "./window.js";

const CHECK_WIDTH = 36;

export class DataTable {
  /**
   * opts: `{ label, onOpen(row, col), onEdit(row, col, cell, done), onSort(colId),
   * onResize(colId, width), onSelect(ids), loadMore(), rowClass(row) }`
   */
  constructor(opts) {
    this.opts = opts;
    this.columns = [];
    this.rows = [];
    this.more = false;
    this.selected = new Set();
    this.active = { row: 0, col: 0 };
    this.editing = null;
    this.head = el("div", { class: "dt-head-wrap" });
    this.body = el("div", { class: "dt-body", role: "rowgroup" });
    this.inner = el("div", { class: "dt-rows" });
    this.body.append(this.inner);
    this.empty = el("div", { class: "dt-empty", hidden: true });
    this.scroller = el("div", { class: "dt-scroll" }, this.head, this.body, this.empty);
    this.node = el("div", { class: "dt", role: "grid", tabindex: "0", "aria-label": opts.label, "aria-multiselectable": "true" }, this.scroller);
    this.scroller.addEventListener("scroll", rafThrottle(() => this.onScroll()));
    this.node.addEventListener("keydown", (e) => this.key(e));
    // A cut text is read in full on hover; a text that fits needs no tooltip.
    this.inner.addEventListener("pointerover", (e) => {
      const cell = e.target.closest?.(".dt-cell");
      if (!cell) return;
      if (cell.scrollWidth > cell.clientWidth) cell.title = cell.textContent;
      else cell.removeAttribute("title");
    });
    new ResizeObserver(rafThrottle(() => this.draw())).observe(this.scroller);
  }

  get rowHeight() {
    return this._rowHeight ??= parseFloat(getComputedStyle(this.node).getPropertyValue("--row-h")) || 32;
  }

  setColumns(columns) {
    this.columns = columns;
    this.active.col = Math.min(this.active.col, Math.max(0, columns.length - 1));
    this.head.replaceChildren(header(this));
    this.layout();
    this.draw();
  }

  /** Column widths into one CSS variable shared by the header and every row. */
  layout() {
    const widths = [CHECK_WIDTH, ...this.columns.map((c) => c.width)].map((w) => `${w}px`);
    this.node.style.setProperty("--dt-cols", `${widths.join(" ")} minmax(0, 1fr)`);
  }

  setRows(rows, more, emptyText) {
    this.rows = rows;
    this.more = more;
    this.selected.clear();
    this.active.row = Math.min(this.active.row, Math.max(0, rows.length - 1));
    this.empty.hidden = rows.length > 0;
    // A line of text, or a whole empty state with its action.
    this.empty.replaceChildren(emptyText ?? "");
    this.scroller.scrollTop = 0;
    this.draw();
    this.selectionChanged();
  }

  appendRows(rows, more) {
    this.rows.push(...rows);
    this.more = more;
    this.draw();
  }

  /** A new record goes on top, whatever the sort: the person just made it. */
  prependRow(row) {
    this.rows.unshift(row);
    this.empty.hidden = true;
    this.draw();
  }

  updateRow(row) {
    const i = this.rows.findIndex((r) => r.id === row.id);
    if (i >= 0) this.rows[i] = row;
    this.draw();
  }

  removeRows(ids) {
    const gone = new Set(ids);
    this.rows = this.rows.filter((r) => !gone.has(r.id));
    ids.forEach((id) => this.selected.delete(id));
    this.empty.hidden = this.rows.length > 0;
    this.draw();
    this.selectionChanged();
  }

  onScroll() {
    // An open cell editor stays: it lies inside the scrolled area and moves with its cell.
    this.draw();
    const s = this.scroller;
    if (this.more && !this.loading && nearEnd({ scrollTop: s.scrollTop, viewport: s.clientHeight, rowHeight: this.rowHeight, total: this.rows.length })) {
      this.loading = true;
      Promise.resolve(this.opts.loadMore?.()).finally(() => (this.loading = false));
    }
  }

  draw() {
    const h = this.rowHeight;
    const total = this.rows.length + (this.more ? 1 : 0);
    this.body.style.height = `${total * h}px`;
    this.node.setAttribute("aria-rowcount", String(total + 1));
    const s = this.scroller;
    const r = visibleRange({ scrollTop: s.scrollTop, viewport: s.clientHeight, rowHeight: h, total });
    this.inner.style.transform = `translateY(${r.top}px)`;
    const out = [];
    for (let i = r.start; i < r.end; i++) out.push(i < this.rows.length ? this.rowNode(i) : el("div", { class: "dt-row dt-loading" }, el("div", { class: "dt-cell" }), el("div", { class: "dt-cell" }, t("loading"))));
    this.inner.replaceChildren(...out);
  }

  rowNode(i) {
    const row = this.rows[i];
    const picked = this.selected.has(row.id);
    const box = el("input", { type: "checkbox", class: "checkbox", checked: picked, "aria-label": t("select_row"), tabindex: "-1", onclick: (e) => e.stopPropagation(), onchange: () => this.toggle(row.id) });
    const cells = this.columns.map((col, c) => {
      const cell = el("div", { class: `dt-cell${col.align === "end" ? " is-end" : ""}${this.active.row === i && this.active.col === c ? " is-active" : ""}`, role: "gridcell", dataset: { col: String(c) } });
      col.render(row, cell);
      return cell;
    });
    const node = el(
      "div",
      { class: `dt-row${picked ? " is-selected" : ""} ${this.opts.rowClass?.(row) ?? ""}`, role: "row", "aria-rowindex": String(i + 2), "aria-selected": String(picked), dataset: { index: String(i) } },
      el("div", { class: "dt-cell dt-check" }, box),
      ...cells,
      el("div", { class: "dt-cell dt-fill" }),
    );
    node.addEventListener("click", (e) => {
      const c = e.target.closest("[data-col]");
      this.moveTo(i, c ? Number(c.dataset.col) : this.active.col, false);
      // The clicked column goes along, so the form opens at its field; Enter opens at the top.
      this.opts.onOpen?.(row, c ? this.columns[Number(c.dataset.col)] : null);
    });
    node.addEventListener("dblclick", (e) => {
      const c = e.target.closest("[data-col]");
      if (c) this.edit(i, Number(c.dataset.col));
    });
    return node;
  }

  /* Selection --------------------------------------------------------------- */

  toggle(id) {
    if (this.selected.has(id)) this.selected.delete(id);
    else this.selected.add(id);
    this.draw();
    this.selectionChanged();
  }

  selectAll(on) {
    this.selected = new Set(on ? this.rows.map((r) => r.id) : []);
    this.draw();
    this.selectionChanged();
  }

  selectionChanged() {
    if (this.selectAllBox) {
      this.selectAllBox.checked = this.rows.length > 0 && this.selected.size === this.rows.length;
      this.selectAllBox.indeterminate = this.selected.size > 0 && this.selected.size < this.rows.length;
    }
    this.opts.onSelect?.([...this.selected]);
  }

  /* Keyboard and the active cell ------------------------------------------------ */

  moveTo(row, col, scroll = true) {
    this.active = { row: Math.max(0, Math.min(row, this.rows.length - 1)), col: Math.max(0, Math.min(col, this.columns.length - 1)) };
    if (scroll) {
      const s = this.scroller;
      const head = this.head.offsetHeight;
      const to = scrollFor({ index: this.active.row, scrollTop: s.scrollTop, viewport: s.clientHeight - head, rowHeight: this.rowHeight });
      if (to !== null) s.scrollTop = to;
    }
    this.draw();
  }

  key(e) {
    if (this.editing || e.target !== this.node || !this.rows.length) return;
    const { row, col } = this.active;
    const page = Math.max(1, Math.floor(this.scroller.clientHeight / this.rowHeight) - 1);
    const moves = {
      ArrowDown: [row + 1, col],
      ArrowUp: [row - 1, col],
      ArrowRight: [row, col + 1],
      ArrowLeft: [row, col - 1],
      PageDown: [row + page, col],
      PageUp: [row - page, col],
      Home: e.ctrlKey ? [0, 0] : [row, 0],
      End: e.ctrlKey ? [this.rows.length - 1, col] : [row, this.columns.length - 1],
    };
    if (moves[e.key]) this.moveTo(...moves[e.key]);
    else if (e.key === "Enter" && !e.shiftKey) this.opts.onOpen?.(this.rows[row]);
    else if (e.key === "F2" || (e.key === "Enter" && e.shiftKey)) this.edit(row, col);
    else if (e.key === " ") this.toggle(this.rows[row].id);
    else return;
    e.preventDefault();
  }

  /* Editing in a cell: the screen gives the editor, the table places it ------------ */

  edit(i, c) {
    const col = this.columns[c];
    const row = this.rows[i];
    if (!col?.editable?.(row) || !this.opts.onEdit) return;
    this.moveTo(i, c);
    const cell = this.inner.querySelector(`[data-index="${i}"] [data-col="${c}"]`);
    if (!cell) return;
    const slot = el("div", { class: "dt-editor" });
    const r = cell.getBoundingClientRect();
    const host = this.scroller.getBoundingClientRect();
    slot.style.top = `${r.top - host.top + this.scroller.scrollTop}px`;
    slot.style.left = `${r.left - host.left + this.scroller.scrollLeft}px`;
    slot.style.minWidth = `${r.width}px`;
    this.scroller.append(slot);
    const done = () => {
      slot.remove();
      this.editing = null;
      this.node.focus();
    };
    this.editing = this.opts.onEdit(row, col, slot, done);
  }
}
