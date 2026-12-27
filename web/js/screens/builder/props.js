// The right column of the builder: the settings of the chosen collection, own form, page,
// block or rule. Blocks, forms and rules have their own modules; collections and pages
// are here.

import { el } from "../../core/dom.js";
import { icon } from "../../ui/icon.js";
import { actionList } from "../../ui/action-list.js";
import { t, title } from "../../core/i18n.js";
import { confirmDialog } from "../../ui/dialog.js";
import { collectionMenu, renameCollection } from "../collection-dialogs.js";
import { later } from "./later.js";
import { newForm } from "./tables.js";
import { archivePage, attachProcess, detachProcess, updatePage } from "./ops.js";
import { processDef } from "../../core/processes.js";
import { ruleProps } from "./rules.js";
import { actionsList } from "./actions.js";
import { interfaceList } from "./interfaces.js";
import { isWidget } from "../../core/blocks.js";

export function drawProps(b) {
  // On the canvas, nothing chosen is the open page.
  const page = !b.sel && b.mode === "pages" ? b.currentPage() : null;
  const s = b.sel ?? (page ? { kind: "page", id: page.id } : null);
  const head = el("h2", { class: "builder-head" }, t("properties"));
  if (!s) return [head, el("p", { class: "text-muted" }, b.mode === "pages" ? t("canvas_no_pages_text") : t("props_none"))];
  if (s.kind === "collection") return [head, collectionProps(b, b.store.collections.get(s.id))];
  if (s.kind === "form") return [head, later(b, "forms", () => import("./form-editor.js"), (m) => m.formProps(b, b.store.forms.get(s.id)))];
  if (s.kind === "rule") return [head, ruleProps(b, b.store.rules.get(s.id))];
  const chosen = b.store.pages.get(s.id);
  if (s.kind === "page") return [head, pageProps(b, chosen)];
  return [head, blockPropsOf(b, chosen, s.n)];
}

function blockPropsOf(b, page, n) {
  if (isWidget(page.blocks[n])) return later(b, "widgets", () => import("./widgets.js"), (m) => m.widgetProps(b, page, n));
  return later(b, "blocks", () => import("./block-props.js"), (m) => m.blockProps(b, page, n));
}

export { actionList };

/** A line "label: value" of the properties. */
export const prop = (label, ...value) => el("div", { class: "props-row" }, el("span", { class: "props-label" }, label), el("span", { class: "props-value" }, value));

/** A link to a core detail in the wiki (docs/066): kinds of views and widgets. */
export const wikiLink = (id, text) => el("a", { href: `/wiki/${id}`, target: "_blank", rel: "noopener" }, text);

function collectionProps(b, c) {
  const { app, store } = b;
  const schema = store.schemaOf(c);
  const forms = store.formsOf(c.id);
  return el(
    "div",
    { class: "props" },
    propsTitle("table", t("collection"), c.name, { b, rename: (name) => renameCollection(app, c.id, name) }),
    prop(t("kind_schema"), c.own ? t("own_table") : title(schema?.title) || c.schema),
    prop(t("records_fields"), String(store.fieldsOf(c.id).length)),
    interfaceList(b, c),
    processList(b, c, schema),
    actionsList(b, c),
    el("h4", { class: "props-sub" }, t("forms_own")),
    forms.length ? el("ul", { class: "props-links" }, forms.map((f) => el("li", {}, el("button", { type: "button", class: "btn btn-link", onclick: () => b.select({ kind: "form", id: f.id }) }, f.name)))) : el("p", { class: "text-muted" }, t("forms_none")),
    actionList([{ label: t("form_new"), run: () => newForm(b, c.id) }, ...collectionMenu(app, c.id)]),
  );
}

/** Processes leading the collection's records, and those of the catalog that fit it. */
function processList(b, c, schema) {
  const { store } = b;
  const attached = new Set(c.processes.map((a) => a.process));
  const fitting = (schema?.processes ?? []).filter((id) => !attached.has(id));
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
    attached.size
      ? el("ul", { class: "props-links" }, [...attached].map((id) => line(id, (p) => el("button", { type: "button", class: "btn btn-ghost btn-small", disabled: !p, onclick: () => detach(p) }, t("process_detach")))))
      : el("p", { class: "text-muted" }, fitting.length ? t("processes_none") : t("processes_none_fit")),
    fitting.length
      ? el("ul", { class: "props-links" }, fitting.map((id) => line(id, () => el("button", { type: "button", class: "btn btn-small", onclick: () => attachProcess(store, c, id) }, t("process_attach")))))
      : null,
  ];
}

/**
 * The head of the settings: what it is, with its icon, and its name. With `rename` the
 * name is a button that turns into a field: Enter or leaving it saves, Esc keeps it.
 */
export function propsTitle(mark, kind, name, { b = null, rename = null } = {}) {
  const heading = el("h3", { class: "props-title" }, rename ? null : name);
  if (rename) {
    const edit = el("button", { type: "button", class: "props-title-edit", title: t("rename"), onclick: () => editName(b, heading, name, rename) }, el("span", {}, name), icon("edit"));
    heading.append(edit);
  }
  return el("div", { class: "props-head" }, icon(mark, "props-icon"), el("div", { class: "props-names" }, el("span", { class: "props-kind text-muted" }, kind), heading));
}

function editName(b, heading, name, rename) {
  const input = el("input", { class: "input props-title-input", value: name, maxlength: "100", "aria-label": t("rename") });
  const release = b.holdDraw();
  let done = false;
  const finish = async (save) => {
    if (done) return;
    done = true;
    const typed = input.value.trim();
    if (save && typed && typed !== name) await rename(typed);
    release();
    b.draw();
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") finish(true);
    else if (e.key === "Escape") finish(false);
  });
  input.addEventListener("blur", () => finish(true));
  heading.replaceChildren(input);
  input.focus();
  input.select();
}

/** The page: its name, typed in place; its blocks; taking it away comes last. */
function pageProps(b, page) {
  const { store } = b;
  const archive = async () => {
    if (await confirmDialog(t("page_archive"), t("page_archive_text", { name: page.name }), { confirm: t("page_archive"), danger: true })) archivePage(store, page);
  };
  const name = el("input", { class: "input", value: page.name, maxlength: "100", "aria-label": t("name") });
  name.addEventListener("change", () => {
    const v = name.value.trim();
    const now = store.pages.get(page.id);
    if (v && now && v !== now.name) updatePage(store, now, { name: v });
    else name.value = now?.name ?? page.name;
  });
  return el(
    "div",
    { class: "props" },
    propsTitle("page", t("page"), page.name),
    el("label", { class: "field" }, el("span", { class: "field-label" }, t("name")), name),
    prop(t("blocks"), String(page.blocks.length)),
    el("p", { class: "text-muted props-note" }, page.blocks.length ? t("page_hint_blocks") : t("canvas_drop")),
    actionList([{ label: t("page_archive"), danger: true, run: archive }]),
  );
}
