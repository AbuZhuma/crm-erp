// The builder's catalog: details of the packages by kind, with search. Only what fits the
// section is shown; "show all" adds the rest with the reason — the schema or interface
// that is missing and the schemas that would give it.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { createCollection } from "../collection-dialogs.js";
import { createSection } from "../section-dialogs.js";
import { processDef } from "../../core/processes.js";
import { attachProcess } from "./ops.js";
import { enableRule } from "./rules.js";
import { attachAction } from "./actions.js";

const KINDS = ["schema", "view", "widget", "form", "process", "action", "rule", "template"];

/** The title of any detail the client knows: schema, interface, view, form, process, action, rule, widget, metric, template; `*` is any table. */
export function detailTitle(store, id) {
  if (id === "*") return t("widget_any_table");
  const { catalog } = store;
  const d =
    catalog.widgets.find((w) => w.id === id) ??
    catalog.metrics.find((m) => m.id === id) ?? store.schemas.get(id) ?? store.views.get(id) ?? store.packageForms.get(id) ?? store.templates.get(id) ?? processDef(id) ?? store.actionDefs.get(id) ?? store.ruleDefs.get(id) ?? store.catalog.interfaces?.find((i) => i.id === id);
  return title(d?.title) || id;
}

export function drawCatalog(b) {
  const state = b.catalogState;
  const list = el("div", { class: "cat-list" });
  const redraw = () => fill(list, items(b));
  const search = el("input", { class: "input", type: "search", value: state.q, placeholder: t("search"), "aria-label": t("search"), oninput: () => ((state.q = search.value), redraw()) });
  const all = el("input", { type: "checkbox", class: "checkbox", checked: state.all, onchange: () => ((state.all = all.checked), redraw()) });
  redraw();
  return [el("h2", { class: "builder-head" }, t("catalog")), el("div", { class: "cat-tools" }, search, el("label", { class: "check-row" }, all, el("span", {}, t("cat_show_all")))), list];
}

function items(b) {
  if (!b.items) return el("p", { class: "text-muted" }, t("loading"));
  if (b.items.error) return el("p", { class: "message message-error" }, b.items.error);
  const { store } = b;
  const q = b.catalogState.q.trim().toLowerCase();
  const shown = b.items.filter((i) => (b.catalogState.all || i.fits) && (!q || i.id.includes(q) || detailTitle(store, i.id).toLowerCase().includes(q)));
  if (!shown.length) return el("p", { class: "text-muted" }, t("nothing_found"));
  return KINDS.map((kind) => {
    const group = shown.filter((i) => i.kind === kind);
    if (!group.length) return null;
    return el("section", { class: "cat-group" }, el("h3", { class: "cat-group-title" }, t(`cat_${kind}`)), el("ul", { class: "cat-items" }, group.map((i) => item(b, i))));
  });
}

function item(b, i) {
  const { store } = b;
  const wiki = el("a", { class: "btn btn-ghost btn-small", href: `/wiki/${i.id}`, target: "_blank", rel: "noopener", title: t("wiki_open"), "aria-label": `${t("wiki_open")}: ${detailTitle(store, i.id)}` }, "?");
  return el(
    "li",
    { class: `cat-item${i.fits ? "" : " is-off"}` },
    el("div", { class: "cat-main" }, el("span", { class: "cat-title" }, detailTitle(store, i.id)), el("span", { class: "cat-id text-muted" }, i.id)),
    i.fits ? null : missing(store, i),
    el("div", { class: "cat-actions" }, wiki, i.fits ? action(b, i) : null),
  );
}

function missing(store, i) {
  return el(
    "ul",
    { class: "cat-missing" },
    i.missing.map((m) => {
      const by = m.given_by.map((id) => detailTitle(store, id)).join(", ");
      return el("li", {}, t("cat_needs", { what: detailTitle(store, m.needs) }), by ? el("span", { class: "text-muted" }, ` · ${t("cat_given_by", { list: by })}`) : null);
    }),
  );
}

function action(b, i) {
  const { app, store } = b;
  const button = (label, run, disabled = false, hint = null) => el("button", { type: "button", class: "btn btn-small", disabled, title: hint, onclick: run }, label);
  if (i.kind === "schema") return button(`+ ${t("collection")}`, () => createCollection(app, b.id, { schema: i.id, onMade: (c) => b.select({ kind: "collection", id: c.id }) }));
  if (i.kind === "view") return button(`+ ${t("cat_to_page")}`, () => b.addView(i));
  if (i.kind === "widget") return button(`+ ${t("cat_to_page")}`, async () => (await import("./widgets.js")).addWidget(b, i.id));
  if (i.kind === "template") return button(`+ ${t("section")}`, () => createSection(app, null, { template: i.id }));
  if (i.kind === "process") return processAction(b, i, button);
  if (i.kind === "action") return actionAction(b, i, button);
  if (i.kind === "rule") return ruleAction(b, i, button);
  // A package form goes to the chosen block, if the block's collection fits it.
  const page = b.page();
  const block = b.sel?.kind === "block" && page ? page.blocks[b.sel.n] : null;
  const fits = Boolean(block) && i.collections.includes(block.collection);
  return button(t("cat_use_form"), () => b.useForm(i.id), !fits, fits ? null : t("cat_use_form_hint"));
}

/** A process is attached to the chosen collection, if it fits and is not attached yet. */
function processAction(b, i, button) {
  const c = b.sel?.kind === "collection" ? b.store.collections.get(b.sel.id) : null;
  const fits = Boolean(c) && i.collections.includes(c.id) && !c.processes.some((a) => a.process === i.id);
  return button(t("process_attach"), () => attachProcess(b.store, c, i.id), !fits, fits ? null : t("cat_attach_hint"));
}

/** An action is attached to the chosen collection, like a process. */
function actionAction(b, i, button) {
  const c = b.sel?.kind === "collection" ? b.store.collections.get(b.sel.id) : null;
  const fits = Boolean(c) && i.collections.includes(c.id) && !(c.actions ?? []).some((a) => a.action === i.id);
  return button(t("action_attach"), () => attachAction(b, c, i.id), !fits, fits ? null : t("cat_attach_hint"));
}

/** A rule is turned on once per section; when it is there, the button chooses it. */
function ruleAction(b, i, button) {
  const row = b.store.rulesIn(b.id).find((r) => r.rule === i.id);
  if (row) return button(t("rule_show"), () => b.select({ kind: "rule", id: row.id }));
  return button(t("rule_enable"), () => enableRule(b, i.id), !b.store.rules);
}
