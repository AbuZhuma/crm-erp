// The right column of the builder: the settings of the chosen collection, own form, page
// or block. Blocks and forms have their own modules; collections and pages are here.

import { el } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { confirmDialog } from "../../ui/dialog.js";
import { collectionMenu } from "../collection-dialogs.js";
import { nameDialog } from "../workspace-dialogs.js";
import { blockProps } from "./block-props.js";
import { formProps } from "./form-editor.js";
import { newForm } from "./structure.js";
import { archivePage, updatePage } from "./ops.js";

export function drawProps(b) {
  const s = b.sel;
  const head = el("h2", { class: "builder-head" }, t("properties"));
  if (!s) return [head, el("p", { class: "text-muted" }, t("props_none"))];
  if (s.kind === "collection") return [head, collectionProps(b, b.store.collections.get(s.id))];
  if (s.kind === "form") return [head, formProps(b, b.store.forms.get(s.id))];
  const page = b.store.pages.get(s.id);
  if (s.kind === "page") return [head, pageProps(b, page)];
  return [head, blockProps(b, page, s.n)];
}

/** Items of a "⋯" menu (`{ label, run, danger? }` and "-") as a column of buttons. */
export function actionList(items) {
  return el(
    "div",
    { class: "props-actions" },
    items.filter((i) => i !== "-").map((i) => el("button", { type: "button", class: `btn${i.danger ? " btn-danger" : ""}`, disabled: i.disabled, onclick: i.run }, i.label)),
  );
}

/** A line "label: value" of the properties. */
export const prop = (label, ...value) => el("div", { class: "props-row" }, el("span", { class: "props-label" }, label), el("span", { class: "props-value" }, value));

export const wikiLink = (id, text) => el("a", { href: `/wiki/${id}`, target: "_blank", rel: "noopener" }, text);

function collectionProps(b, c) {
  const { app, store } = b;
  const schema = store.schemaOf(c);
  const forms = store.formsOf(c.id);
  return el(
    "div",
    { class: "props" },
    el("h3", { class: "props-title" }, c.name),
    prop(t("kind_schema"), wikiLink(c.schema, title(schema?.title) || c.schema)),
    prop(t("records_fields"), String(store.fieldsOf(c.id).length)),
    el("h4", { class: "props-sub" }, t("forms_own")),
    forms.length ? el("ul", { class: "props-links" }, forms.map((f) => el("li", {}, el("button", { type: "button", class: "btn btn-link", onclick: () => b.select({ kind: "form", id: f.id }) }, f.name)))) : el("p", { class: "text-muted" }, t("forms_none")),
    actionList([{ label: `+ ${t("form_new")}`, run: () => newForm(b, c.id) }, ...collectionMenu(app, c.id)]),
  );
}

function pageProps(b, page) {
  const { store } = b;
  const siblings = store.pagesIn(page.section_id);
  const i = siblings.findIndex((p) => p.id === page.id);
  const move = (by) => updatePage(store, page, { position: siblings[i + by].position });
  const archive = async () => {
    if (await confirmDialog(t("page_archive"), t("page_archive_text", { name: page.name }), { confirm: t("page_archive"), danger: true })) archivePage(store, page);
  };
  return el(
    "div",
    { class: "props" },
    el("h3", { class: "props-title" }, page.name),
    prop(t("blocks"), String(page.blocks.length)),
    page.blocks.length ? null : el("p", { class: "text-muted" }, t("page_add_hint")),
    actionList([
      { label: t("rename"), run: () => nameDialog(t("rename"), page.name, (name) => updatePage(store, page, { name })) },
      { label: t("move_up"), disabled: i <= 0, run: () => move(-1) },
      { label: t("move_down"), disabled: i >= siblings.length - 1, run: () => move(1) },
      { label: t("page_archive"), danger: true, run: archive },
    ]),
  );
}
