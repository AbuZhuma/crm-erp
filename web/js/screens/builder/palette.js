// What can be added to the page (docs/085), by what it is, not by package: tables first —
// a new empty one, the section's tables no page shows, ready tables of the packages — then
// widgets, the core's first. A card is dragged onto the page or clicked to go to the end
// of the open page. Only what fits the section is offered.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { draggable } from "../../ui/drag.js";
import { icon } from "../../ui/icon.js";
import { detailTitle, itemIcon } from "./names.js";
import { dropItem } from "./place.js";

const OPEN_KEY = "builder-palette-open";
const CORE = "core";

const packageOf = (id) => id.split(".")[0];

export function drawPalette(b) {
  const state = b.paletteState;
  const list = el("div", { class: "pal-list" });
  const search = el("input", { class: "input", type: "search", value: state.q, placeholder: t("search"), "aria-label": t("search"), oninput: () => ((state.q = search.value), list.replaceChildren(...content(b))) });
  list.append(...content(b));
  return [el("h2", { class: "builder-head" }, t("pal_add")), el("div", { class: "pal-tools" }, el("div", { class: "pal-search" }, icon("search"), search)), list];
}

/** Does `text` match what is searched for? */
function matches(b, text) {
  const q = b.paletteState.q.trim().toLowerCase();
  return !q || text.toLowerCase().includes(q);
}

function content(b) {
  if (!b.items) return [el("p", { class: "text-muted" }, t("loading"))];
  if (b.items.error) return [el("p", { class: "message message-error" }, b.items.error)];
  const parts = [tables(b), views(b), widgets(b)].filter(Boolean);
  return parts.length ? parts : [el("p", { class: "text-muted" }, t("nothing_found"))];
}

function tables(b) {
  const { store } = b;
  const fresh = matches(b, t("collection_new")) ? [card(b, { kind: "new-table", id: "new" }, t("collection_new"), "plus", t("target_new_hint"))] : [];
  const off = b
    .offPage()
    .filter((c) => matches(b, c.name))
    .map((c) => card(b, { kind: "table", id: c.id }, c.name, "table", t("pal_off_page")));
  const ready = byPackage(
    b,
    b.items.filter((i) => i.kind === "schema" && i.fits),
  );
  const readyGroup = ready.length ? group(b, "ready", t("pal_ready_tables"), ready.reduce((n, g) => n + g.items.length, 0), ready.map((g) => subgroup(b, g))) : null;
  if (!fresh.length && !off.length && !readyGroup) return null;
  return el("section", { class: "pal-part" }, el("h3", { class: "pal-part-head" }, t("collections")), el("ul", { class: "pal-items" }, fresh, off), readyGroup);
}

/** Views over a table of any section: the notebook (docs/091). */
function views(b) {
  if (!matches(b, t("pal_notebook"))) return null;
  return el("section", { class: "pal-part" }, el("h3", { class: "pal-part-head" }, t("pal_views")), el("ul", { class: "pal-items" }, card(b, { kind: "notebook", id: "notebook" }, t("pal_notebook"), "book", t("pal_notebook_hint"))));
}

function widgets(b) {
  const all = byPackage(
    b,
    b.items.filter((i) => i.kind === "widget" && i.fits),
  );
  if (!all.length) return null;
  const core = all.find((g) => g.pkg === CORE);
  const rest = all.filter((g) => g.pkg !== CORE);
  return el(
    "section",
    { class: "pal-part" },
    el("h3", { class: "pal-part-head" }, t("pal_widgets")),
    core ? el("ul", { class: "pal-items" }, core.items.map((i) => card(b, i, detailTitle(b.store, i.id), itemIcon(b.store, i)))) : null,
    rest.map((g) => group(b, `w:${g.pkg}`, g.name, g.items.length, [el("ul", { class: "pal-items" }, g.items.map((i) => card(b, i, detailTitle(b.store, i.id), itemIcon(b.store, i))))])),
  );
}

/** Items by package, the search applied: `[{ pkg, name, items }]`. */
function byPackage(b, items) {
  const { store } = b;
  const groups = new Map();
  for (const i of items) {
    if (!matches(b, detailTitle(store, i.id))) continue;
    const pkg = packageOf(i.id);
    if (!groups.has(pkg)) groups.set(pkg, { pkg, name: title(store.catalog.packages.find((p) => p.id === pkg)?.title) || pkg, items: [] });
    groups.get(pkg).items.push(i);
  }
  return [...groups.values()];
}

function subgroup(b, g) {
  return el("div", { class: "pal-sub" }, el("p", { class: "pal-sub-head text-muted" }, g.name), el("ul", { class: "pal-items" }, g.items.map((i) => card(b, i, detailTitle(b.store, i.id), "table"))));
}

/** A folded group: open while searching, else as last left (closed at first). */
function group(b, key, name, count, body) {
  const remembered = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
  const open = Boolean(b.paletteState.q.trim()) || Boolean(remembered[key]);
  const node = el("details", { class: "pal-group", open });
  const head = el("summary", { class: "pal-group-head", onclick: () => remember(key, !node.open) }, icon("chevron-down", "pal-group-mark"), el("span", {}, name), el("span", { class: "pal-count text-muted" }, String(count)));
  node.append(head, ...body);
  return node;
}

function remember(key, open) {
  const all = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
  all[key] = open;
  localStorage.setItem(OPEN_KEY, JSON.stringify(all));
}

/** The core detail a widget is built on, for its «?»: the wiki holds details only. */
function wikiKind(store, i) {
  return i.kind === "widget" ? (store.catalog.widgets.find((w) => w.id === i.id)?.widget_kind ?? null) : null;
}

function card(b, i, name, mark, sub = null) {
  const go = () => dropItem(b, i, b.currentPage(), null);
  const main = el(
    "div",
    { class: "pal-main", role: "button", tabindex: "0", title: t("pal_hint_block"), onclick: go, onkeydown: (e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), go()) },
    icon(mark, "pal-icon"),
    el("span", { class: "pal-names" }, el("span", { class: "pal-title" }, name), sub ? el("span", { class: "pal-note text-muted" }, sub) : null),
  );
  const kind = wikiKind(b.store, i);
  const wiki = kind ? el("a", { class: "btn btn-ghost btn-icon btn-small pal-help", href: `/wiki/${kind}`, target: "_blank", rel: "noopener", title: t("wiki_open"), "aria-label": `${t("wiki_open")}: ${name}` }, icon("help")) : null;
  const node = el("li", { class: `pal-item${i.kind === "new-table" ? " is-new" : ""}` }, main, wiki);
  draggable(node, { start: () => b.dragStarted({ type: "palette", item: i }), label: () => name, onEnd: () => b.dragEnded() });
  return node;
}
