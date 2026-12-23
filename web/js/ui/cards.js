// Records as cards: a grid of tiles. The first column is the card's title, a column
// marked `badge` sits in its corner, the others are "label: value" lines. The next page
// loads when the end of the grid comes into view. The interface matches the data
// table's, so a collection view shows either one.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";

export class CardGrid {
  /** opts: `{ label, onOpen(row), loadMore(), rowClass(row) }` */
  constructor(opts) {
    this.opts = opts;
    this.columns = [];
    this.rows = [];
    this.more = false;
    this.selected = new Set();
    this.list = el("div", { class: "cards-grid", role: "list", "aria-label": opts.label });
    this.empty = el("div", { class: "dt-empty", hidden: true });
    this.end = el("div", { class: "cards-more" });
    this.node = el("div", { class: "cards", tabindex: "-1" }, this.list, this.empty, this.end);
    this.watch = new IntersectionObserver((seen) => seen.some((e) => e.isIntersecting) && this.next(), { root: this.node, rootMargin: "300px" });
    this.watch.observe(this.end);
    this.list.addEventListener("keydown", (e) => this.key(e));
  }

  setColumns(columns) {
    this.columns = columns;
    this.draw();
  }

  setRows(rows, more, emptyText) {
    this.rows = rows;
    this.more = more;
    this.empty.hidden = rows.length > 0;
    // A line of text, or a whole empty state with its action.
    this.empty.replaceChildren(emptyText ?? "");
    this.node.scrollTop = 0;
    this.draw();
  }

  appendRows(rows, more) {
    this.rows.push(...rows);
    this.more = more;
    this.list.append(...rows.map((r) => this.card(r)));
    this.drawEnd();
  }

  prependRow(row) {
    this.rows.unshift(row);
    this.empty.hidden = true;
    this.list.prepend(this.card(row));
  }

  updateRow(row) {
    const i = this.rows.findIndex((r) => r.id === row.id);
    if (i < 0) return;
    this.rows[i] = row;
    this.list.querySelector(`[data-id="${CSS.escape(row.id)}"]`)?.replaceWith(this.card(row));
  }

  removeRows(ids) {
    const gone = new Set(ids);
    this.rows = this.rows.filter((r) => !gone.has(r.id));
    for (const id of ids) this.list.querySelector(`[data-id="${CSS.escape(id)}"]`)?.remove();
    this.empty.hidden = this.rows.length > 0;
  }

  /** Cards have no selection; the collection view asks anyway. */
  selectAll() {}

  draw() {
    this.list.replaceChildren(...this.rows.map((r) => this.card(r)));
    this.drawEnd();
  }

  drawEnd() {
    this.end.textContent = this.more ? t("loading") : "";
  }

  next() {
    if (!this.more || this.loading) return;
    this.loading = true;
    Promise.resolve(this.opts.loadMore?.()).finally(() => (this.loading = false));
  }

  card(row) {
    const [first, ...rest] = this.columns.filter((c) => !c.badge);
    const badge = this.columns.find((c) => c.badge);
    const head = el("h3", { class: "card-title" });
    first?.render(row, head);
    if (!head.childNodes.length) head.textContent = "—";
    const corner = el("span", { class: "card-badge" });
    badge?.render(row, corner);
    const lines = [];
    for (const col of rest) {
      const value = el("dd", {});
      col.render(row, value);
      if (value.childNodes.length) lines.push(el("dt", {}, col.label), value);
    }
    return el(
      "article",
      { class: `card ${this.opts.rowClass?.(row) ?? ""}`, role: "listitem", tabindex: "0", dataset: { id: row.id }, onclick: () => this.opts.onOpen?.(row) },
      el("header", { class: "card-head" }, head, corner),
      lines.length ? el("dl", { class: "card-fields" }, lines) : null,
    );
  }

  /** Arrows move between cards, Enter opens one. */
  key(e) {
    const card = e.target.closest(".card");
    if (!card) return;
    const cards = [...this.list.children];
    const i = cards.indexOf(card);
    const across = Math.max(1, Math.round(this.list.clientWidth / card.offsetWidth));
    const to = { ArrowRight: i + 1, ArrowLeft: i - 1, ArrowDown: i + across, ArrowUp: i - across }[e.key];
    if (e.key === "Enter") this.opts.onOpen?.(this.rows[i]);
    else if (to !== undefined) cards[Math.max(0, Math.min(to, cards.length - 1))]?.focus();
    else return;
    e.preventDefault();
  }

  focus() {
    (this.list.querySelector(".card.is-open") ?? this.list.firstElementChild ?? this.node).focus();
  }

  destroy() {
    this.watch.disconnect();
  }
}
