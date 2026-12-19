// The middle column of the builder: the section's collections, each with its own forms,
// its pages, each with its blocks, and the rules turned on in it. A click chooses an item; its settings open on the
// right.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { createCollection } from "../collection-dialogs.js";
import { nameDialog } from "../workspace-dialogs.js";
import { createForm } from "./ops.js";
import { statusBadge } from "./rules.js";
import { tabs } from "../../ui/tabs.js";
import { later } from "./later.js";
import { detailTitle } from "./catalog.js";

function same(a, b) {
  return Boolean(a && b) && a.kind === b.kind && a.id === b.id && (a.n ?? null) === (b.n ?? null);
}

/** One row of the tree: a button that chooses `sel`. */
function row(b, sel, label, hint, level = 0) {
  const chosen = same(b.sel, sel);
  return el(
    "li",
    { class: `bs-row bs-level-${level}` },
    el("button", { type: "button", class: `bs-item${chosen ? " is-selected" : ""}`, "aria-current": chosen ? "true" : null, onclick: () => b.select(sel) }, el("span", { class: "bs-label" }, label), hint ? el("span", { class: "bs-hint text-muted" }, hint) : null),
  );
}

function group(heading, add, rows, empty) {
  return el(
    "section",
    { class: "bs-group" },
    el("div", { class: "bs-head" }, el("h3", { class: "bs-title" }, heading), add),
    rows.length ? el("ul", { class: "bs-list" }, rows) : el("p", { class: "text-muted bs-empty" }, empty),
  );
}

const addButton = (label, run) => el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: run }, `+ ${label}`);

/** The column's head: its title and the switch between the list and the scheme. */
function head(b) {
  const modes = [{ id: "list", label: t("graph_list") }, { id: "scheme", label: t("graph_scheme") }];
  const pick = (id) => {
    b.structureMode = id;
    b.draw();
  };
  return el("div", { class: "builder-head-row" }, el("h2", { class: "builder-head" }, t("structure")), tabs(modes, b.structureMode, { label: t("structure"), onPick: pick }));
}

export function drawStructure(b) {
  const { app, store } = b;
  if (b.structureMode === "scheme") return [head(b), later(b, "scheme", () => import("./scheme.js"), (m) => m.drawScheme(b))];
  const collections = store.collectionsIn(b.id);
  const collRows = collections.flatMap((c) => [
    row(b, { kind: "collection", id: c.id }, c.name, title(store.schemaOf(c)?.title)),
    ...store.formsOf(c.id).map((f) => row(b, { kind: "form", id: f.id }, f.name, t("kind_form"), 1)),
  ]);
  const pages = store.pagesIn(b.id);
  const pageRows = pages.flatMap((p) => [
    row(b, { kind: "page", id: p.id }, p.name, t("blocks_n", { n: p.blocks.length })),
    ...p.blocks.map((blk, n) => (blk.widget ? row(b, { kind: "block", id: p.id, n }, detailTitle(store, blk.widget), t("kind_widget"), 1) : row(b, { kind: "block", id: p.id, n }, store.collections.get(blk.collection)?.name ?? blk.collection, title(store.views.get(blk.view)?.title), 1))),
  ]);
  return [
    head(b),
    group(t("collections"), addButton(t("collection"), () => createCollection(app, b.id, { onMade: (c) => b.select({ kind: "collection", id: c.id }) })), collRows, t("section_empty")),
    group(t("pages"), addButton(t("page"), () => b.addPage()), pageRows, t("pages_none")),
    group(t("rules"), null, ruleRows(b), store.rules ? t("rules_none") : t("loading")),
  ];
}

/** Rules of the section, by title; each with whether it is on. */
function ruleRows(b) {
  const { store } = b;
  const named = store.rulesIn(b.id).map((r) => ({ r, name: title(store.ruleDefs.get(r.rule)?.title) || r.rule }));
  return named.sort((x, y) => x.name.localeCompare(y.name)).map(({ r, name }) => row(b, { kind: "rule", id: r.id }, name, statusBadge(r)));
}

/** A new own form of a collection, chosen right away. */
export function newForm(b, collId) {
  return nameDialog(t("form_new"), "", async (name) => {
    const f = await createForm(b.store, collId, name);
    if (f) b.select({ kind: "form", id: f.id });
  });
}
