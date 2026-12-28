// A build's thumbnail, drawn from its summary (docs/072): no stored picture, so it always
// matches what is inside. A space or section shows its side panel with the real section
// names and its first page with blocks by their width; blocks show the blocks alone.

import { el } from "../core/dom.js";
import { title } from "../core/i18n.js";

const MAX_SECTIONS = 7;
const MAX_BLOCKS = 8;

/** A block as a box of its width: a table with its column heads, a chart with bars. */
export function blockBox(b) {
  const kind = String(b.kind ?? "");
  const span = Math.min(4, Math.max(1, Number(b.width) || 4));
  const box = el("div", { class: `mk-block mk-block-${b.widget ? "widget" : "view"} mk-span-${span}`, title: title(b.title) || kind });
  if (!b.widget) {
    const cols = (b.columns ?? []).slice(0, 4);
    box.append(el("div", { class: "mk-cols" }, cols.map((c) => el("span", {}, title(c)))));
    for (let i = 0; i < 3; i++) box.append(el("div", { class: "mk-row" }));
  } else if (kind.includes("line")) {
    box.append(el("div", { class: "mk-line" }));
  } else if (kind.includes("number") || kind.includes("progress")) {
    box.append(el("div", { class: "mk-number" }, "123"));
  } else {
    box.append(el("div", { class: "mk-bars" }, [3, 5, 2, 6, 4].map((h) => el("span", { class: `mk-h${h}` }))));
  }
  return box;
}

function firstPage(preview) {
  for (const s of preview.sections ?? []) {
    const p = (s.pages ?? []).find((x) => (x.blocks ?? []).length);
    if (p) return { section: s, page: p };
  }
  return null;
}

export function thumbnail(build, { large = false } = {}) {
  const p = build.preview ?? {};
  const box = el("div", { class: `mk-thumb${large ? " mk-thumb-large" : ""}`, "aria-hidden": "true" });
  if (build.kind === "blocks") {
    box.append(el("div", { class: "mk-page mk-page-only" }, (p.blocks ?? []).slice(0, MAX_BLOCKS).map(blockBox)));
    return box;
  }
  if (build.kind === "data") {
    const tables = (p.tables ?? []).slice(0, MAX_BLOCKS).map((x) => blockBox({ width: 2, columns: [x.name, String(x.records)] }));
    box.append(el("div", { class: "mk-page mk-page-only" }, tables));
    return box;
  }
  const first = firstPage(p);
  const side = el(
    "div",
    { class: "mk-side" },
    (p.sections ?? []).slice(0, MAX_SECTIONS).map((s) =>
      el("span", { class: `mk-side-item mk-depth-${Math.min(3, s.depth)}${s.category ? " is-category" : ""}${first?.section === s ? " is-active" : ""}` }, s.name),
    ),
  );
  const blocks = first ? first.page.blocks.slice(0, MAX_BLOCKS).map(blockBox) : [];
  box.append(side, el("div", { class: "mk-page" }, blocks));
  return box;
}
