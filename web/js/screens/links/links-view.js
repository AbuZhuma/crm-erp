// The links of a section drawn (docs/085): each table a card with its fields, each rule a
// card; a reference field's line leaves its own row and ends at the table it points at;
// a rule's lines come from the table it listens to and go to the table it writes. Cards
// are placed by the layered layout of graph-layout.js, lines are SVG under them. The
// wheel zooms, dragging the field moves it, «Fit» shows it whole. A card's «●» dragged
// onto another table makes a link: the screen asks the field's name.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { icon } from "../../ui/icon.js";
import { layout } from "../../ui/graph-layout.js";
import { linksGraph } from "./links-graph.js";

const SVG = "http://www.w3.org/2000/svg";
const ZOOM_MIN = 0.3;
const ZOOM_MAX = 2;
const LABEL_H = 18;

function svg(tag, attrs = {}) {
  const node = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined) node.setAttribute(k, v);
  return node;
}

/** A path through the layout's points: straight inside a column, a soft curve across each gap. */
function pathOf(points) {
  let d = `M${points[0].x},${points[0].y}`;
  for (let i = 1; i < points.length; i++) {
    const a = points[i - 1];
    const b = points[i];
    if (i % 2 === 0) {
      const mx = (a.x + b.x) / 2;
      d += ` C${mx},${a.y} ${mx},${b.y} ${b.x},${b.y}`;
    } else d += ` L${b.x},${b.y}`;
  }
  return d;
}

export class LinksView {
  /** `s`: the links screen — its store, section, what is chosen, and `linkTo(from, to)`. */
  constructor(s) {
    this.s = s;
    this.zoom = 1;
    this.dx = 0;
    this.dy = 0;
    this.count = -1;
    this.inner = el("div", { class: "lk-inner" });
    this.view = el("div", { class: "lk-view", tabindex: "0", "aria-label": t("links") }, this.inner);
    const tools = el(
      "div",
      { class: "lk-tools" },
      el("button", { type: "button", class: "btn btn-small", title: t("graph_zoom_out"), "aria-label": t("graph_zoom_out"), onclick: () => this.zoomBy(1 / 1.2) }, "−"),
      el("button", { type: "button", class: "btn btn-small", title: t("graph_zoom_in"), "aria-label": t("graph_zoom_in"), onclick: () => this.zoomBy(1.2) }, "+"),
      el("button", { type: "button", class: "btn btn-small", onclick: () => this.fit() }, t("graph_fit")),
    );
    this.hint = el("p", { class: "lk-hint" });
    this.node = el("div", { class: "lk" }, this.legend(), tools, this.view, this.hint);
    this.view.addEventListener("wheel", (e) => this.wheel(e), { passive: false });
    this.view.addEventListener("pointerdown", (e) => this.pan(e));
  }

  get store() {
    return this.s.store;
  }

  legend() {
    const item = (kind, text) => el("li", {}, el("span", { class: `lk-key lk-key-${kind}` }), text);
    return el("ul", { class: "lk-legend", "aria-label": t("lk_legend") }, item("ref", t("lk_key_ref")), item("watch", t("lk_key_watch")), item("write", t("lk_key_write")));
  }

  draw() {
    // Cards are measured to be placed: that needs the page.
    if (!this.node.isConnected) return void requestAnimationFrame(() => this.node.isConnected && this.draw());
    const data = linksGraph(this.store, this.s.id);
    const cards = new Map(data.nodes.map((n) => [n.id, this.card(n)]));
    this.lines = svg("svg", { class: "lk-lines", "aria-hidden": "true" });
    fill(this.inner, this.lines, [...cards.values()]);
    const measure = el("span", { class: "lk-label" });
    this.inner.append(measure);
    const labelSize = (e) => {
      if (e.kind === "ref") return null;
      measure.textContent = e.label;
      return { w: measure.offsetWidth + 8, h: LABEL_H };
    };
    const lay = layout({ nodes: data.nodes, edges: data.edges, size: (n) => ({ w: cards.get(n.id).offsetWidth, h: cards.get(n.id).offsetHeight }), labelSize, gapX: 96, gapY: 32 });
    measure.remove();
    for (const [id, box] of lay.nodes) Object.assign(cards.get(id).style, { left: `${box.x}px`, top: `${box.y}px` });
    Object.assign(this.inner.style, { width: `${lay.width}px`, height: `${lay.height}px` });
    this.lines.setAttribute("width", lay.width);
    this.lines.setAttribute("height", lay.height);
    this.lines.append(this.markers());
    for (const r of lay.edges) this.line(r, cards, lay.nodes);
    this.hint.textContent = !data.nodes.length ? t("lk_empty") : data.edges.some((e) => e.kind === "ref") ? t("lk_hint") : t("lk_hint_first");
    // A table more or less: all of it is shown again; otherwise the zoom stays as it was left.
    if (this.count !== data.nodes.length) {
      this.count = data.nodes.length;
      this.fit();
    } else this.apply();
  }

  markers() {
    const defs = svg("defs");
    for (const kind of ["ref", "watch", "write"]) {
      const m = svg("marker", { id: `lk-arrow-${kind}`, viewBox: "0 0 10 10", refX: "9", refY: "5", markerWidth: "10", markerHeight: "10", markerUnits: "userSpaceOnUse", orient: "auto-start-reverse" });
      m.append(svg("path", { d: "M0,0 L10,5 L0,10 z", class: `lk-arrow lk-arrow-${kind}` }));
      defs.append(m);
    }
    return defs;
  }

  card(n) {
    const s = this.s;
    const chosen = s.sel && ((n.kind === "table" && s.sel.kind === "collection" && `c:${s.sel.id}` === n.id) || (n.kind === "rule" && s.sel.kind === "rule" && `r:${s.sel.id}` === n.id));
    if (n.kind === "rule") {
      return el(
        "div",
        { class: `lk-card is-rule${chosen ? " is-selected" : ""}`, dataset: { id: n.id }, role: "button", tabindex: "0", onclick: () => s.select({ kind: "rule", id: n.row.id }) },
        el("div", { class: "lk-card-head" }, icon("rule", "lk-icon"), el("span", { class: "lk-name" }, n.name)),
        el("div", { class: "lk-sub" }, n.on ? t("rule_on") : t("rule_off")),
      );
    }
    const c = n.c;
    const port = n.here && !s.readOnly ? el("button", { type: "button", class: "lk-port", title: t("lk_port"), "aria-label": `${t("lk_port")}: ${c.name}`, onpointerdown: (e) => this.linkDrag(e, c) }) : null;
    return el(
      "div",
      { class: `lk-card${n.here ? "" : " is-other"}${chosen ? " is-selected" : ""}`, dataset: { id: n.id, table: c.id }, role: "button", tabindex: "0", onclick: (e) => !e.target.closest(".lk-port") && s.select({ kind: "collection", id: c.id }) },
      el("div", { class: "lk-card-head" }, icon("table", "lk-icon"), el("span", { class: "lk-name" }, c.name), port),
      n.here ? null : el("div", { class: "lk-sub" }, t("lk_other_section", { name: n.section })),
      n.fields.length ? el("ul", { class: "lk-fields" }, n.fields.map((f) => el("li", { class: `lk-field${f.type === "core.ref" ? " is-ref" : ""}`, dataset: { field: f.id } }, el("span", { class: "lk-field-name" }, title(f.title)), el("span", { class: "lk-field-type" }, title(this.store.types.get(f.type)?.title) || f.type)))) : n.here ? el("p", { class: "lk-sub" }, t("lk_no_fields")) : null,
      n.processes.length ? el("div", { class: "lk-proc" }, icon("process"), n.processes.join(", ")) : null,
    );
  }

  /** One line; a reference starts at its field's row. A click on it chooses the link. */
  line(r, cards, boxes) {
    const e = r.edge;
    const points = r.points.map((p) => ({ ...p }));
    if (e.kind === "ref" && !r.back) {
      const row = cards.get(e.from).querySelector(`.lk-field[data-field="${CSS.escape(e.field)}"]`);
      if (row) points[0].y = points[1].y = boxes.get(e.from).y + row.offsetTop + row.offsetHeight / 2;
    }
    const d = pathOf(points);
    const chosen = this.s.sel?.kind === "link" && this.s.sel.coll === e.coll && this.s.sel.field === e.field;
    const g = svg("g", { class: `lk-edge lk-edge-${e.kind}${chosen ? " is-selected" : ""}` });
    g.append(svg("path", { d, class: "lk-path", "marker-end": `url(#lk-arrow-${e.kind})` }));
    if (e.kind === "ref") {
      g.append(svg("circle", { cx: points[0].x, cy: points[0].y, r: 4, class: "lk-dot" }));
      const hit = svg("path", { d, class: "lk-hit" });
      hit.addEventListener("click", () => this.s.select({ kind: "link", coll: e.coll, field: e.field }));
      const tip = svg("title");
      tip.textContent = e.label;
      hit.append(tip);
      g.append(hit);
    }
    if (r.label) {
      const lb = svg("foreignObject", { x: r.label.x, y: r.label.y, width: r.label.w, height: r.label.h });
      lb.append(el("span", { class: "lk-label" }, e.label));
      g.append(lb);
    }
    this.lines.append(g);
  }

  /** From a card's «●» to another table: a line follows the pointer, the table under it is lit. */
  linkDrag(e, from) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    const start = e.currentTarget.getBoundingClientRect();
    const a = this.toInner(start.left + start.width / 2, start.top + start.height / 2);
    const temp = svg("path", { class: "lk-temp" });
    this.lines.append(temp);
    let over = null;
    const move = (ev) => {
      const b = this.toInner(ev.clientX, ev.clientY);
      const mx = (a.x + b.x) / 2;
      temp.setAttribute("d", `M${a.x},${a.y} C${mx},${a.y} ${mx},${b.y} ${b.x},${b.y}`);
      const card = document.elementFromPoint(ev.clientX, ev.clientY)?.closest(".lk-card[data-table]");
      const next = card && card.dataset.table !== from.id ? card : null;
      if (next !== over) {
        over?.classList.remove("is-target");
        next?.classList.add("is-target");
        over = next;
      }
    };
    const stop = (done) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("keydown", esc, true);
      temp.remove();
      over?.classList.remove("is-target");
      if (done && over) this.s.linkTo(from.id, over.dataset.table);
    };
    const up = () => stop(true);
    const esc = (ev) => ev.key === "Escape" && (ev.preventDefault(), stop(false));
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("keydown", esc, true);
  }

  toInner(x, y) {
    const r = this.view.getBoundingClientRect();
    return { x: (x - r.left - this.dx) / this.zoom, y: (y - r.top - this.dy) / this.zoom };
  }

  apply() {
    this.inner.style.transform = `translate(${this.dx}px, ${this.dy}px) scale(${this.zoom})`;
  }

  /** The whole scheme in view, below the legend and above the hint, never larger than it is. */
  fit() {
    const r = this.view.getBoundingClientRect();
    const w = this.inner.offsetWidth || 1;
    const h = this.inner.offsetHeight || 1;
    const top = 56;
    const bottom = this.hint.textContent ? 80 : 16;
    this.zoom = Math.max(ZOOM_MIN, Math.min(1, (r.width - 32) / w, (r.height - top - bottom) / h));
    this.dx = Math.max(16, (r.width - w * this.zoom) / 2);
    this.dy = top + Math.max(0, (r.height - top - bottom - h * this.zoom) / 2);
    this.apply();
  }

  /** Zoom by `k` around a point of the view (its middle by default). */
  zoomBy(k, x = null, y = null) {
    const r = this.view.getBoundingClientRect();
    const px = x ?? r.width / 2;
    const py = y ?? r.height / 2;
    const next = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, this.zoom * k));
    this.dx = px - ((px - this.dx) * next) / this.zoom;
    this.dy = py - ((py - this.dy) * next) / this.zoom;
    this.zoom = next;
    this.apply();
  }

  wheel(e) {
    e.preventDefault();
    const r = this.view.getBoundingClientRect();
    this.zoomBy(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX - r.left, e.clientY - r.top);
  }

  /** Dragging the empty field moves the whole scheme. */
  pan(e) {
    if (e.button !== 0 || e.target.closest(".lk-card, .lk-hit, button")) return;
    const x0 = e.clientX - this.dx;
    const y0 = e.clientY - this.dy;
    this.view.setPointerCapture(e.pointerId);
    this.view.classList.add("is-panning");
    const move = (ev) => {
      this.dx = ev.clientX - x0;
      this.dy = ev.clientY - y0;
      this.apply();
    };
    const up = () => {
      this.view.removeEventListener("pointermove", move);
      this.view.removeEventListener("pointerup", up);
      this.view.classList.remove("is-panning");
    };
    this.view.addEventListener("pointermove", move);
    this.view.addEventListener("pointerup", up);
  }
}
