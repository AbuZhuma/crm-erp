// The builder's palette (docs/025): the details of the packages that fit the section, by
// package, with a search and a filter of kinds. A card is dragged onto the page canvas,
// or clicked to go where the builder points now: the open page, the chosen table or
// block. "Show all" adds what does not fit, with what it lacks.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { draggable } from "../../ui/drag.js";
import { icon } from "../../ui/icon.js";
import { toast } from "../../ui/toast.js";
import { createSection } from "../section-dialogs.js";
import { attachProcess } from "./ops.js";
import { enableRule } from "./rules.js";
import { attachAction } from "./actions.js";
import { detailTitle, itemIcon } from "./names.js";
import { BLOCK_KINDS, dropItem, formFits, putForm } from "./place.js";

const KINDS = ["schema", "view", "widget", "form", "process", "action", "rule", "template"];
/** Cards that are dragged: blocks and forms onto the canvas, processes, actions, rules and schemas onto the tables, templates into the section tree. */
const DRAGGED = new Set([...BLOCK_KINDS, "form", "template", "process", "action", "rule"]);
const OPEN_KEY = "builder-palette-open";

const packageOf = (id) => id.split(".")[0];

export function drawPalette(b) {
  const state = b.paletteState;
  const list = el("div", { class: "pal-list" });
  const kinds = el("div", { class: "pal-kinds", role: "group", "aria-label": t("pal_kinds") });
  const redraw = () => (fill(kinds, kindChips(b, redraw)), fill(list, groups(b)));
  const search = el("input", { class: "input", type: "search", value: state.q, placeholder: t("search"), "aria-label": t("search"), oninput: () => ((state.q = search.value), redraw()) });
  const all = el("input", { type: "checkbox", class: "checkbox", checked: state.all, onchange: () => ((state.all = all.checked), redraw()) });
  redraw();
  return [
    el("h2", { class: "builder-head" }, t("palette")),
    el("div", { class: "pal-tools" }, el("div", { class: "pal-search" }, icon("search"), search), kinds, el("label", { class: "check-row pal-all" }, all, el("span", {}, t("cat_show_all")))),
    list,
  ];
}

/** What the search and "show all" let through, before the kind filter. */
function matching(b) {
  const { store } = b;
  const q = b.paletteState.q.trim().toLowerCase();
  return b.items.filter((i) => (b.paletteState.all || i.fits) && (!q || i.id.includes(q) || detailTitle(store, i.id).toLowerCase().includes(q)));
}

function kindChips(b, redraw) {
  if (!Array.isArray(b.items)) return null;
  const present = new Set(matching(b).map((i) => i.kind));
  const state = b.paletteState;
  const chip = (kind, label) =>
    el("button", { type: "button", class: `chip pal-chip${state.kind === kind ? " is-on" : ""}`, "aria-pressed": String(state.kind === kind), onclick: () => ((state.kind = kind), redraw()) }, kind ? icon(itemIcon(b.store, { kind, id: "" })) : null, label);
  return [chip(null, t("pal_all")), ...KINDS.filter((k) => present.has(k)).map((k) => chip(k, t(`cat_${k}`)))];
}

function groups(b) {
  if (!b.items) return el("p", { class: "text-muted" }, t("loading"));
  if (b.items.error) return el("p", { class: "message message-error" }, b.items.error);
  const { store } = b;
  const state = b.paletteState;
  const shown = matching(b).filter((i) => !state.kind || i.kind === state.kind);
  if (!shown.length) return el("p", { class: "text-muted" }, t("nothing_found"));
  const byPackage = new Map();
  for (const i of shown.sort((x, y) => KINDS.indexOf(x.kind) - KINDS.indexOf(y.kind))) {
    const pkg = packageOf(i.id);
    if (!byPackage.has(pkg)) byPackage.set(pkg, []);
    byPackage.get(pkg).push(i);
  }
  const used = new Set(store.collectionsIn(b.id).map((c) => packageOf(c.schema)));
  const remembered = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
  const searching = Boolean(state.q.trim());
  return [...byPackage].map(([pkg, items]) => {
    const name = title(store.catalog.packages.find((p) => p.id === pkg)?.title) || pkg;
    // Open: while searching, as last left, or the packages the section's tables come from.
    const open = searching || (remembered[pkg] ?? (used.size === 0 || used.has(pkg)));
    const head = el("summary", { class: "pal-group-head", onclick: () => remember(pkg, !group.open) }, icon("chevron-down", "pal-group-mark"), el("span", {}, name), el("span", { class: "pal-count text-muted" }, String(items.length)));
    const group = el("details", { class: "pal-group", open }, head, el("ul", { class: "pal-items" }, items.map((i) => card(b, i))));
    return group;
  });
}

function remember(pkg, open) {
  const all = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
  all[pkg] = open;
  localStorage.setItem(OPEN_KEY, JSON.stringify(all));
}

/** The core detail a palette item is built on, for its «?»: the wiki holds details only. */
function wikiKind(store, i) {
  if (i.kind === "view") return store.views.get(i.id)?.view_kind ?? null;
  if (i.kind === "widget") return store.catalog.widgets.find((w) => w.id === i.id)?.widget_kind ?? null;
  return null;
}

function card(b, i) {
  const { store } = b;
  const name = detailTitle(store, i.id);
  const go = () => use(b, i);
  const main = el(
    "div",
    { class: "pal-main", role: "button", tabindex: "0", title: i.fits ? hint(i) : null, onclick: go, onkeydown: (e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), go()) },
    icon(itemIcon(store, i), "pal-icon"),
    el("span", { class: "pal-title" }, name),
  );
  const kind = wikiKind(store, i);
  const wiki = kind ? el("a", { class: "btn btn-ghost btn-icon btn-small pal-help", href: `/wiki/${kind}`, target: "_blank", rel: "noopener", title: t("wiki_open"), "aria-label": `${t("wiki_open")}: ${name}` }, icon("help")) : null;
  const node = el("li", { class: `pal-item${i.fits ? "" : " is-off"}` }, main, wiki, i.fits ? null : missing(store, i));
  if (i.fits && DRAGGED.has(i.kind)) draggable(node, { start: () => b.dragStarted({ type: "palette", item: i }), label: () => name, onEnd: () => b.dragEnded() });
  return node;
}

/** What a click on the card does, said in its tooltip. */
function hint(i) {
  if (BLOCK_KINDS.has(i.kind)) return t("pal_hint_block");
  if (i.kind === "form") return t("pal_hint_form");
  if (i.kind === "process" || i.kind === "action") return t("pal_hint_table");
  if (i.kind === "rule") return t("pal_hint_rule");
  if (i.kind === "template") return t("pal_hint_template");
  return null;
}

function missing(store, i) {
  return el(
    "ul",
    { class: "pal-missing" },
    i.missing.map((m) => {
      const by = m.given_by.map((id) => detailTitle(store, id)).join(", ");
      return el("li", {}, t("cat_needs", { what: detailTitle(store, m.needs) }), by ? el("span", { class: "text-muted" }, ` · ${t("cat_given_by", { list: by })}`) : null);
    }),
  );
}

/** A click: the card goes where the builder points now, or says what to choose first. */
async function use(b, i) {
  const { app, store } = b;
  if (!i.fits) return toast(t("pal_not_fit"));
  if (BLOCK_KINDS.has(i.kind)) {
    b.setMode("pages");
    return dropItem(b, i, b.currentPage(), null);
  }
  if (i.kind === "template") return createSection(app, null, { template: i.id });
  if (i.kind === "rule") {
    const row = store.rulesIn(b.id).find((r) => r.rule === i.id);
    return row ? b.select({ kind: "rule", id: row.id }) : enableRule(b, i.id);
  }
  if (i.kind === "form") {
    const page = b.page();
    const block = b.sel?.kind === "block" && page ? page.blocks[b.sel.n] : null;
    return formFits(store, i, block) ? putForm(b, i, page, b.sel.n) : toast(t("cat_use_form_hint"));
  }
  const c = b.sel?.kind === "collection" ? store.collections.get(b.sel.id) : null;
  const fits = Boolean(c) && i.collections.includes(c.id);
  if (i.kind === "process") {
    if (!fits || c.processes.some((a) => a.process === i.id)) return toast(t("cat_attach_hint"));
    return attachProcess(store, c, i.id);
  }
  if (i.kind === "action") {
    if (!fits || (c.actions ?? []).some((a) => a.action === i.id)) return toast(t("pal_action_hint"));
    return attachAction(b, c, i.id);
  }
  return null;
}
