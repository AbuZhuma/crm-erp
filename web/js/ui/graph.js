// A scheme with lines (docs/021): boxes and arrows in SVG, laid out by graph-layout.js.
// It only shows: nothing is drawn or moved by hand. The wheel zooms, dragging the field
// moves it, "Fit" shows it whole; arrows walk the boxes, Enter chooses one.
//
// Nodes: `{ id, label, sub?, kind?, current?, final?, initial?, muted? }`.
// Edges: `{ from, to, label?, kind? }`; two edges between the same boxes become one line.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { layout, wrapText } from "./graph-layout.js";

const SVG = "http://www.w3.org/2000/svg";
const PAD_X = 12;
const LINE_H = 16;
const LABEL_MAX = 150;
const NODE_MIN = 72;
const ZOOM_MIN = 0.2;
const ZOOM_MAX = 2.5;
let measureCtx = null;
let arrowSeq = 0;

function svg(tag, attrs = {}, ...children) {
  const node = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== null && v !== undefined && v !== false) node.setAttribute(k, v);
  for (const c of children.flat()) if (c) node.append(c);
  return node;
}

/** Text width in the page's font; a fair guess where there is no canvas. */
function measurer(font) {
  measureCtx ??= document.createElement("canvas").getContext("2d");
  if (!measureCtx) return (s) => s.length * 7;
  return (s) => {
    measureCtx.font = font;
    return measureCtx.measureText(s).width;
  };
}

/** Edges between the same two boxes, one line with both names. */
function merged(edges) {
  const by = new Map();
  for (const e of edges) {
    const key = `${e.from}\u0000${e.to}`;
    const seen = by.get(key);
    if (!seen) by.set(key, { ...e });
    else if (e.label) seen.label = seen.label ? `${seen.label}, ${e.label}` : e.label;
  }
  return [...by.values()];
}

/** The path of a line: straight inside columns, a curve across each gap. */
function linePath(points) {
  let d = `M${points[0].x},${points[0].y}`;
  for (let i = 1; i < points.length; i++) {
    const p = points[i - 1];
    const q = points[i];
    if (i % 2 === 1) {
      // Straight inside a column: a zero-length piece would turn the arrow.
      if (Math.abs(q.x - p.x) + Math.abs(q.y - p.y) > 0.5) d += ` L${q.x},${q.y}`;
    } else {
      const mx = (p.x + q.x) / 2;
      d += ` C${mx},${p.y} ${mx},${q.y} ${q.x},${q.y}`;
    }
  }
  return d;
}

export class Graph {
  /**
   * `label`: what the scheme shows, for screen readers. `onSelect(id)`: a box was chosen
   * (none: boxes are only looked at). `selected`: the chosen box.
   */
  constructor({ nodes, edges, label, onSelect = null, selected = null, className = "" }) {
    this.nodesIn = nodes;
    this.onSelect = onSelect;
    this.selected = selected;
    this.view = { x: 0, y: 0, k: 1 };
    this.moved = false;
    this.arrow = `graph-arrow-${++arrowSeq}`;
    this.field = svg("g", { class: "graph-field" });
    this.svg = svg("svg", { class: "graph-svg", role: "group", "aria-label": label }, svg("defs", {}, svg("marker", { id: this.arrow, viewBox: "0 0 10 10", refX: "9", refY: "5", markerWidth: "8", markerHeight: "8", orient: "auto-start-reverse" }, svg("path", { d: "M0,0 L10,5 L0,10 z", class: "graph-arrowhead" }))), this.field);
    const tool = (text, hint, run) => el("button", { type: "button", class: "btn btn-small", title: hint, "aria-label": hint, onclick: run }, text);
    this.node = el(
      "div",
      { class: `graph ${className}`.trim() },
      el("div", { class: "graph-tools" }, tool("−", t("graph_zoom_out"), () => this.zoomBy(1 / 1.25)), tool("+", t("graph_zoom_in"), () => this.zoomBy(1.25)), tool(t("graph_fit"), t("graph_fit"), () => this.fit())),
      this.svg,
    );
    this.draw(nodes, merged(edges));
    this.listen();
  }

  draw(nodes, edges) {
    const style = getComputedStyle(document.documentElement);
    const font = `${style.getPropertyValue("--fs-sm").trim() || "13px"} ${style.fontFamily || "sans-serif"}`;
    const measure = measurer(font);
    const lines = new Map(nodes.map((n) => [n.id, wrapText(n.label, LABEL_MAX, measure)]));
    const size = (n) => {
      const text = [...lines.get(n.id), n.sub ?? ""];
      const w = Math.max(NODE_MIN, ...text.map((s) => measure(s) + 2 * PAD_X));
      return { w: Math.ceil(w), h: (lines.get(n.id).length + (n.sub ? 1 : 0)) * LINE_H + 16 };
    };
    const labelLines = new Map(edges.map((e) => [e, e.label ? wrapText(e.label, LABEL_MAX, measure) : null]));
    const labelSize = (e) => {
      const ls = labelLines.get(e);
      return ls ? { w: Math.ceil(Math.max(...ls.map(measure))) + 8, h: ls.length * LINE_H + 2 } : null;
    };
    this.layout = layout({ nodes, edges, size, labelSize });
    const g = this.layout;
    const parts = [];
    for (const line of g.edges) {
      const e = line.edge;
      parts.push(svg("path", { class: `graph-edge${e.kind ? ` kind-${e.kind}` : ""}${line.back ? " is-back" : ""}`, d: linePath(line.points), "marker-end": `url(#${this.arrow})` }));
    }
    for (const line of g.edges) {
      if (!line.label) continue;
      const l = line.label;
      const text = svg("text", { class: "graph-label", x: l.x + l.w / 2, y: l.y + 1 }, labelLines.get(line.edge).map((s, i) => svg("tspan", { x: l.x + l.w / 2, dy: i ? LINE_H : 13 }, s)));
      parts.push(svg("g", {}, svg("rect", { class: "graph-label-bg", x: l.x, y: l.y, width: l.w, height: l.h, rx: 2 }), text));
    }
    this.boxes = new Map();
    for (const n of nodes) {
      const b = g.nodes.get(n.id);
      const marks = ["graph-node", n.kind ? `kind-${n.kind}` : "", n.current ? "is-current" : "", n.final ? "is-final" : "", n.muted ? "is-muted" : "", this.onSelect && !n.muted ? "is-choosable" : ""].filter(Boolean).join(" ");
      const text = svg("text", { class: "graph-text", x: b.x + b.w / 2, y: b.y + 8 }, [...lines.get(n.id).map((s, i) => svg("tspan", { x: b.x + b.w / 2, dy: i ? LINE_H : 13 }, s)), n.sub ? svg("tspan", { class: "graph-sub", x: b.x + b.w / 2, dy: LINE_H }, n.sub) : null]);
      const box = svg(
        "g",
        { class: marks, tabindex: "-1", role: this.onSelect && !n.muted ? "button" : "img", "aria-label": [n.label, n.sub, n.current ? t("graph_current") : null].filter(Boolean).join(", "), "aria-current": n.current ? "true" : null, "data-id": n.id },
        svg("rect", { class: "graph-box", x: b.x, y: b.y, width: b.w, height: b.h, rx: 3 }),
        n.final ? svg("rect", { class: "graph-box-inner", x: b.x + 3, y: b.y + 3, width: b.w - 6, height: b.h - 6, rx: 2 }) : null,
        n.initial ? svg("g", { class: "graph-entry" }, svg("circle", { cx: b.x - 18, cy: b.y + b.h / 2, r: 4 }), svg("path", { d: `M${b.x - 14},${b.y + b.h / 2} L${b.x},${b.y + b.h / 2}`, "marker-end": `url(#${this.arrow})` })) : null,
        text,
      );
      this.boxes.set(n.id, box);
      parts.push(box);
    }
    this.field.replaceChildren(...parts);
    this.markSelected();
    const first = this.boxes.get(this.selected) ?? this.boxes.get(nodes.find((n) => n.current)?.id) ?? this.boxes.values().next().value;
    if (first) first.setAttribute("tabindex", "0");
  }

  /** Show another box as chosen, without drawing again. */
  select(id) {
    this.selected = id;
    this.markSelected();
  }

  markSelected() {
    for (const [id, box] of this.boxes) box.classList.toggle("is-selected", id === this.selected);
  }

  apply() {
    const { x, y, k } = this.view;
    this.field.setAttribute("transform", `translate(${x} ${y}) scale(${k})`);
  }

  /** The whole scheme in view, never larger than its own size. */
  fit() {
    const w = this.svg.clientWidth;
    const h = this.svg.clientHeight;
    if (!w || !h) return;
    const g = this.layout;
    const k = Math.min(1, w / g.width, h / g.height);
    this.view = { k, x: (w - g.width * k) / 2, y: (h - g.height * k) / 2 };
    this.moved = false;
    this.apply();
  }

  /** Zoom around a point of the field (its middle by default). */
  zoomBy(factor, px = this.svg.clientWidth / 2, py = this.svg.clientHeight / 2) {
    const { x, y, k } = this.view;
    const nk = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, k * factor));
    this.view = { k: nk, x: px - ((px - x) * nk) / k, y: py - ((py - y) * nk) / k };
    this.moved = true;
    this.apply();
  }

  /** Bring a box into view if it is outside. */
  reveal(id) {
    const b = this.layout.nodes.get(id);
    const { x, y, k } = this.view;
    const w = this.svg.clientWidth;
    const h = this.svg.clientHeight;
    const left = x + b.x * k;
    const top = y + b.y * k;
    let dx = 0;
    let dy = 0;
    if (left < 8) dx = 8 - left;
    else if (left + b.w * k > w - 8) dx = w - 8 - (left + b.w * k);
    if (top < 8) dy = 8 - top;
    else if (top + b.h * k > h - 8) dy = h - 8 - (top + b.h * k);
    if (dx || dy) {
      this.view = { k, x: x + dx, y: y + dy };
      this.apply();
    }
  }

  focus(id) {
    const box = this.boxes.get(id);
    if (!box) return;
    for (const b of this.boxes.values()) b.setAttribute("tabindex", "-1");
    box.setAttribute("tabindex", "0");
    box.focus({ preventScroll: true });
    this.reveal(id);
  }

  choose(id) {
    const n = this.nodesIn.find((x) => x.id === id);
    if (!this.onSelect || !n || n.muted) return;
    this.select(id);
    this.onSelect(id);
    // Choosing may draw the screen again around this scheme: keep the place.
    this.focus(id);
  }

  /** The box an arrow key leads to: the next in the column, or the nearest in the next one. */
  neighbour(id, key) {
    const boxes = [...this.layout.nodes.values()];
    const b = this.layout.nodes.get(id);
    const mid = (x) => x.y + x.h / 2;
    if (key === "ArrowUp" || key === "ArrowDown") {
      const col = boxes.filter((x) => x.layer === b.layer).sort((p, q) => p.y - q.y);
      return col[col.indexOf(b) + (key === "ArrowDown" ? 1 : -1)]?.id;
    }
    const step = key === "ArrowRight" ? 1 : -1;
    for (let l = b.layer + step; l >= 0 && boxes.some((x) => x.layer >= l); l += step) {
      const col = boxes.filter((x) => x.layer === l);
      if (col.length) return col.sort((p, q) => Math.abs(mid(p) - mid(b)) - Math.abs(mid(q) - mid(b)))[0].id;
    }
    return undefined;
  }

  listen() {
    this.svg.addEventListener("keydown", (e) => {
      const id = e.target.closest?.(".graph-node")?.dataset.id;
      if (!id) return;
      if (e.key.startsWith("Arrow")) {
        e.preventDefault();
        const next = this.neighbour(id, e.key);
        if (next) this.focus(next);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        this.choose(id);
      }
    });
    this.svg.addEventListener("click", (e) => {
      const id = e.target.closest?.(".graph-node")?.dataset.id;
      if (id && !this.dragged) this.choose(id);
    });
    this.svg.addEventListener("wheel", (e) => {
      e.preventDefault();
      const r = this.svg.getBoundingClientRect();
      this.zoomBy(Math.exp(-e.deltaY * 0.0015), e.clientX - r.left, e.clientY - r.top);
    }, { passive: false });
    let drag = null;
    this.svg.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      drag = { x: e.clientX, y: e.clientY, vx: this.view.x, vy: this.view.y };
      this.dragged = false;
    });
    this.svg.addEventListener("pointermove", (e) => {
      if (!drag) return;
      const dx = e.clientX - drag.x;
      const dy = e.clientY - drag.y;
      if (!this.dragged && Math.abs(dx) + Math.abs(dy) < 4) return;
      if (!this.dragged) this.svg.setPointerCapture(e.pointerId);
      this.dragged = true;
      this.moved = true;
      this.svg.classList.add("is-dragging");
      this.view = { ...this.view, x: drag.vx + dx, y: drag.vy + dy };
      this.apply();
    });
    const end = () => {
      drag = null;
      this.svg.classList.remove("is-dragging");
    };
    this.svg.addEventListener("pointerup", end);
    this.svg.addEventListener("pointercancel", end);
    // Fit whenever the place changes size, until the person zooms or moves it.
    new ResizeObserver(() => !this.moved && this.fit()).observe(this.svg);
  }
}
