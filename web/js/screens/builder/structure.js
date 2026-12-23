// The builder's "tables" mode: the section's tables, each with its own forms, and the
// rules turned on in it. A click chooses an item; its settings open on the right. The
// pages have the canvas (canvas.js).

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { icon } from "../../ui/icon.js";
import { createCollection } from "../collection-dialogs.js";
import { nameDialog } from "../workspace-dialogs.js";
import { createForm } from "./ops.js";
import { statusBadge } from "./rules.js";

function same(a, b) {
  return Boolean(a && b) && a.kind === b.kind && a.id === b.id && (a.n ?? null) === (b.n ?? null);
}

/** One row of the tree: a button that chooses `sel`. */
function row(b, sel, mark, label, hint, level = 0) {
  const chosen = same(b.sel, sel);
  return el(
    "li",
    { class: `bs-row bs-level-${level}` },
    el("button", { type: "button", class: `bs-item${chosen ? " is-selected" : ""}`, "aria-current": chosen ? "true" : null, onclick: () => b.select(sel) }, icon(mark, "bs-icon"), el("span", { class: "bs-label" }, label), hint ? el("span", { class: "bs-hint text-muted" }, hint) : null),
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

const addButton = (label, run) => el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: run }, icon("plus"), label);

export function drawStructure(b) {
  const { app, store } = b;
  const collRows = store.collectionsIn(b.id).flatMap((c) => [
    row(b, { kind: "collection", id: c.id }, "table", c.name, title(store.schemaOf(c)?.title)),
    ...store.formsOf(c.id).map((f) => row(b, { kind: "form", id: f.id }, "form", f.name, t("kind_form"), 1)),
  ]);
  return [
    group(t("collections"), addButton(t("collection"), () => createCollection(app, b.id, { onMade: (c) => b.select({ kind: "collection", id: c.id }) })), collRows, t("section_empty")),
    group(t("rules"), null, ruleRows(b), store.rules ? t("rules_none") : t("loading")),
  ];
}

/** Rules of the section, by title; each with whether it is on. */
function ruleRows(b) {
  const { store } = b;
  const named = store.rulesIn(b.id).map((r) => ({ r, name: title(store.ruleDefs.get(r.rule)?.title) || r.rule }));
  return named.sort((x, y) => x.name.localeCompare(y.name)).map(({ r, name }) => row(b, { kind: "rule", id: r.id }, "rule", name, statusBadge(r)));
}

/** A new own form of a collection, chosen right away. */
export function newForm(b, collId) {
  return nameDialog(t("form_new"), "", async (name) => {
    const f = await createForm(b.store, collId, name);
    if (f) b.select({ kind: "form", id: f.id });
  });
}
