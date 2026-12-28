// The settings of a table in the builder (docs/085), all in one column: its name, its
// fields set up in place, how its block shows it on the page, its processes and buttons,
// the rules that work with it, its own forms and its role. Parts fold; each stays as it
// was last left.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { actionList } from "../../ui/action-list.js";
import { confirmDialog } from "../../ui/dialog.js";
import { menuButton } from "../../ui/menu.js";
import { nameDialog } from "../workspace-dialogs.js";
import { renameCollection } from "../collection-dialogs.js";
import { processDef } from "../../core/processes.js";
import { actionsList } from "./actions.js";
import { interfaceList } from "./interfaces.js";
import { attachProcess, createForm, detachProcess, updatePage } from "./ops.js";
import { propsTitle } from "./props.js";
import { enableRule, statusBadge } from "./rules.js";
import { fieldsEditor } from "./table-fields.js";
import { removeBlock } from "./place.js";
import { later } from "./later.js";
import * as api from "../../core/api.js";
import { toast } from "../../ui/toast.js";
import { errorText } from "../../core/errors.js";

const OPEN_KEY = "builder-props-open";
/** Parts open until folded: what is set up most. */
const OPEN_FIRST = new Set(["fields", "view"]);

/** A folding part of the settings, remembered open or shut. */
function part(key, label, body, count = null) {
  if (!body) return null;
  const all = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
  const node = el("details", { class: "props-part", open: all[key] ?? OPEN_FIRST.has(key) });
  const head = el("summary", { class: "props-part-head" }, el("span", {}, label), count === null ? null : el("span", { class: "pal-count text-muted" }, String(count)));
  head.addEventListener("click", () => {
    const now = JSON.parse(localStorage.getItem(OPEN_KEY) || "{}");
    now[key] = !node.open;
    localStorage.setItem(OPEN_KEY, JSON.stringify(now));
  });
  node.append(head, el("div", { class: "props-part-body" }, body));
  return node;
}

/** A table: `at` is `{ page, n }` of its block on the page, or null when chosen elsewhere. */
export function tableProps(b, c, at = null) {
  const { app, store } = b;
  const schema = store.schemaOf(c);
  const naming = b.nameNext === c.id;
  b.nameNext = null;
  const view = at ? later(b, "blocks", () => import("./block-props.js"), (m) => m.viewSettings(b, at.page, at.n)) : null;
  const kind = c.own ? t("collection") : `${t("collection")} · ${title(schema?.title) || ""}`;
  return el(
    "div",
    { class: "props" },
    propsTitle("table", kind, c.name, { b, rename: (name) => renameCollection(app, c.id, name), editing: naming }),
    part("fields", t("tf_fields"), fieldsEditor(b, c), store.fieldsOf(c.id).length),
    part("view", t("props_on_page"), view),
    part("logic", t("props_logic"), hasLogic(b, c, schema) ? [processList(b, c, schema), actionsList(b, c)] : null),
    part("rules", t("rules"), rulesFor(b, c), rulesOf(b, c).length),
    part("forms", t("forms_own"), formsList(b, c), store.formsOf(c.id).length),
    c.own ? part("role", t("ifaces"), interfaceList(b, c)) : null,
    actionList([at ? { label: t("block_remove"), run: () => removeBlock(b, at.page, at.n) } : null, { label: t("collection_archive"), danger: true, run: () => archive(b, c) }].filter(Boolean)),
  );
}

/** Has the table processes or buttons, or any that would fit it? */
function hasLogic(b, c, schema) {
  const { store } = b;
  if (c.processes.length || (c.actions ?? []).length || (schema?.processes ?? []).length) return true;
  return [...store.actionDefs.values()].some((d) => store.fits(c.schema, d.requires));
}

async function archive(b, c) {
  const { store } = b;
  const ok = await confirmDialog(t("collection_archive"), t("collection_archive_text", { name: c.name }), { confirm: t("collection_archive"), danger: true });
  if (!ok) return;
  try {
    store.putCollection(await api.post(store.path(`/collections/${c.id}/archive`), {}));
    toast(t("collection_archived", { name: c.name }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
    return;
  }
  await dropBlocksOf(store, c);
}

/** The blocks showing an archived table go from the section's pages with it. */
async function dropBlocksOf(store, c) {
  const shows = (blk) => blk.collection === c.id || Object.values(blk.targets ?? {}).includes(c.id);
  for (const page of store.pagesIn(c.section_id)) {
    if (page.blocks.some(shows)) await updatePage(store, page, { blocks: page.blocks.filter((blk) => !shows(blk)) });
  }
}

/** Processes leading the table's records, and those of its ready table that fit it. */
function processList(b, c, schema) {
  const { store } = b;
  const attached = new Set(c.processes.map((a) => a.process));
  const fitting = (schema?.processes ?? []).filter((id) => !attached.has(id));
  if (!attached.size && !fitting.length) return null;
  const detach = async (p) => {
    const text = t("process_detach_text", { process: title(p.title), name: c.name });
    if (await confirmDialog(t("process_detach"), text, { confirm: t("process_detach"), danger: true })) detachProcess(store, c, p.id);
  };
  const line = (id, action) => {
    const p = processDef(id);
    const field = schema?.fields.find((f) => f.id === p?.field);
    const scheme = p ? el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: async () => (await import("../process-scheme.js")).openProcessScheme(p, field) }, t("graph_scheme")) : null;
    return el("li", { class: "props-process" }, p ? title(p.title) : id, scheme, action(p));
  };
  return [
    el("h4", { class: "props-sub" }, t("processes")),
    attached.size ? el("ul", { class: "props-links" }, [...attached].map((id) => line(id, (p) => el("button", { type: "button", class: "btn btn-ghost btn-small", disabled: !p, onclick: () => detach(p) }, t("process_detach"))))) : null,
    fitting.length ? el("ul", { class: "props-links" }, fitting.map((id) => line(id, () => el("button", { type: "button", class: "btn btn-small", onclick: () => attachProcess(store, c, id) }, t("process_attach"))))) : null,
  ];
}

/** The section's rules that work with the table. */
function rulesOf(b, c) {
  return b.store.rulesIn(b.id).filter((r) => Object.values(r.targets ?? {}).includes(c.id));
}

/** Rules of the catalog one of whose tables this one may be. */
function rulesFitting(b, c) {
  const { store } = b;
  const on = new Set(store.rulesIn(b.id).map((r) => r.rule));
  return [...(store.ruleDefs?.values() ?? [])].filter((d) => !on.has(d.id) && d.targets.some((tg) => store.fits(c.schema, tg.requires)));
}

function rulesFor(b, c) {
  const { store } = b;
  const rows = rulesOf(b, c);
  const free = rulesFitting(b, c);
  if (!rows.length && !free.length) return null;
  return [
    rows.length ? ruleLines(b, rows) : el("p", { class: "text-muted" }, t("props_rules_none")),
    free.length ? menuButton(t("rule_add"), () => free.map((d) => ({ label: title(d.title), icon: "rule", run: () => enableRule(b, d.id) })), "btn btn-small props-add", t("rule_add")) : null,
    store.rules ? null : el("p", { class: "text-muted" }, t("loading")),
  ];
}

/** Rules as lines: a click shows the rule's settings. */
export function ruleLines(b, rows) {
  const { store } = b;
  return el(
    "ul",
    { class: "props-links" },
    rows.map((r) => el("li", { class: "props-process" }, el("button", { type: "button", class: "btn btn-link", onclick: () => b.select({ kind: "rule", id: r.id }) }, title(store.ruleDefs.get(r.rule)?.title) || r.rule), statusBadge(r))),
  );
}

function formsList(b, c) {
  const forms = b.store.formsOf(c.id);
  return [
    forms.length ? el("ul", { class: "props-links" }, forms.map((f) => el("li", {}, el("button", { type: "button", class: "btn btn-link", onclick: () => b.select({ kind: "form", id: f.id }) }, f.name)))) : el("p", { class: "text-muted" }, t("forms_none")),
    el("button", { type: "button", class: "btn btn-small props-add", onclick: () => newForm(b, c.id) }, t("form_new")),
  ];
}

/** A new own form of a table, chosen right away. */
export function newForm(b, collId) {
  return nameDialog(t("form_new"), "", async (name) => {
    const f = await createForm(b.store, collId, name);
    if (f) b.select({ kind: "form", id: f.id });
  });
}
