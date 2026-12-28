// The right column of the builder: the settings of what is chosen — a table (its block on
// the page included), a widget, an own form, a rule, or the page with the section's
// rules. Tables, widgets, forms and rules have their own modules; pages are here.

import { el } from "../../core/dom.js";
import { icon } from "../../ui/icon.js";
import { actionList } from "../../ui/action-list.js";
import { t, title } from "../../core/i18n.js";
import { confirmDialog } from "../../ui/dialog.js";
import { later } from "./later.js";
import { ruleLines, tableProps } from "./table-props.js";
import { archivePage, updatePage } from "./ops.js";
import { enableRule, ruleProps } from "./rules.js";
import { menuButton } from "../../ui/menu.js";
import { isWidget } from "../../core/blocks.js";
import { removeBlock } from "./place.js";

export function drawProps(b) {
  // Nothing chosen is the open page.
  const page = b.sel ? null : b.currentPage();
  const s = b.sel ?? (page ? { kind: "page", id: page.id } : null);
  const head = el("h2", { class: "builder-head" }, t("properties"));
  if (!s) return [head, el("p", { class: "text-muted" }, t("canvas_no_pages_text"))];
  if (s.kind === "collection") return [head, tableProps(b, b.store.collections.get(s.id), placeOf(b, s.id))];
  if (s.kind === "form") return [head, later(b, "forms", () => import("./form-editor.js"), (m) => m.formProps(b, b.store.forms.get(s.id)))];
  if (s.kind === "rule") return [head, ruleProps(b, b.store.rules.get(s.id))];
  const chosen = b.pageById(s.id);
  if (s.kind === "page") return [head, pageProps(b, chosen)];
  return [head, blockPropsOf(b, chosen, s.n)];
}

/** Where the open page shows a table, if it does: its block. */
function placeOf(b, collId) {
  const page = b.currentPage();
  const n = page ? page.blocks.findIndex((blk) => blk.collection === collId && !isWidget(blk)) : -1;
  return n >= 0 ? { page, n } : null;
}

function blockPropsOf(b, page, n) {
  const block = page.blocks[n];
  if (isWidget(block)) return later(b, "widgets", () => import("./widgets.js"), (m) => m.widgetProps(b, page, n));
  const c = b.store.collections.get(block.collection);
  if (c) return tableProps(b, c, { page, n });
  return el("div", {}, el("p", { class: "message message-warning" }, t("block_table_gone")), actionList([{ label: t("block_remove"), run: () => removeBlock(b, page, n) }]));
}

export { actionList };

/** A line "label: value" of the properties. */
export const prop = (label, ...value) => el("div", { class: "props-row" }, el("span", { class: "props-label" }, label), el("span", { class: "props-value" }, value));

/** A link to a core detail in the wiki (docs/066): kinds of views and widgets. */
export const wikiLink = (id, text) => el("a", { href: `/wiki/${id}`, target: "_blank", rel: "noopener" }, text);

/**
 * The head of the settings: what it is, with its icon, and its name. With `rename` the
 * name is a button that turns into a field: Enter or leaving it saves, Esc keeps it.
 */
export function propsTitle(mark, kind, name, { b = null, rename = null, editing = false } = {}) {
  const heading = el("h3", { class: "props-title" }, rename ? null : name);
  if (rename) {
    const edit = el("button", { type: "button", class: "props-title-edit", title: t("rename"), onclick: () => editName(b, heading, name, rename) }, el("span", {}, name), icon("edit"));
    heading.append(edit);
    // A table just made: its name is typed first.
    if (editing) queueMicrotask(() => heading.isConnected && editName(b, heading, name, rename));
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

/** The page: its name, its blocks, the section's rules; taking it away comes last. */
function pageProps(b, page) {
  const { store } = b;
  const archive = async () => {
    if (await confirmDialog(t("page_archive"), t("page_archive_text", { name: page.name }), { confirm: t("page_archive"), danger: true })) archivePage(store, page);
  };
  const name = el("input", { class: "input", value: page.name, maxlength: "100", "aria-label": t("name") });
  name.addEventListener("change", async () => {
    const v = name.value.trim();
    const now = await b.ensurePage(b.pageById(page.id) ?? page);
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
    sectionRules(b),
    page.draft ? null : actionList([{ label: t("page_archive"), danger: true, run: archive }]),
  );
}

/** Every rule turned on in the section, and those of the catalog its tables fit. */
function sectionRules(b) {
  const { store } = b;
  const rows = store.rulesIn(b.id);
  const on = new Set(rows.map((r) => r.rule));
  const free = Array.isArray(b.items) ? b.items.filter((i) => i.kind === "rule" && i.fits && !on.has(i.id)) : [];
  return [
    el("h4", { class: "props-sub" }, t("props_section_rules")),
    rows.length ? ruleLines(b, rows) : el("p", { class: "text-muted" }, free.length ? t("props_rules_none") : t("props_rules_none_fit")),
    free.length ? menuButton(t("rule_add"), () => free.map((i) => ({ label: title(store.ruleDefs.get(i.id)?.title) || i.id, icon: "rule", run: () => enableRule(b, i.id) })), "btn btn-small props-add", t("rule_add")) : null,
  ];
}
