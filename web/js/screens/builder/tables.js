// The builder's "tables" mode (docs/025): the section's tables as cards — schema, fields,
// the processes, actions and own forms on each — and the strip of the section's rules.
// From the palette a process or an action is dropped onto a table card (the cards it fits
// are lit while it is dragged, the rest dimmed), a rule onto the strip, a schema onto the
// free space, which makes a table. A click chooses; settings open on the right.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { dropZone } from "../../ui/drag.js";
import { emptyState } from "../../ui/empty.js";
import { icon } from "../../ui/icon.js";
import { toast } from "../../ui/toast.js";
import { createCollection } from "../collection-dialogs.js";
import { nameDialog } from "../workspace-dialogs.js";
import { attachAction } from "./actions.js";
import { detailTitle } from "./names.js";
import { attachProcess, createForm } from "./ops.js";
import { enableRule, statusBadge } from "./rules.js";

/** Palette kinds dropped onto a table card. */
const ON_TABLE = new Set(["process", "action"]);

export class TablesMode {
  constructor(b) {
    this.b = b;
    this.node = el("div", { class: "builder-tables" });
    dropZone(this.node, { over: (p, x, y) => this.over(p, x, y), leave: () => this.clear(), drop: (p, hint) => this.drop(p, hint) });
  }

  get store() {
    return this.b.store;
  }

  draw() {
    const { b, store } = this;
    const tables = store.collectionsIn(b.id);
    const add = el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: () => this.newTable() }, icon("plus"), t("collection"));
    this.grid = el("div", { class: "bt-grid" }, tables.map((c) => this.card(c)));
    fill(
      this.node,
      el("div", { class: "bt-head" }, el("h3", { class: "bt-title" }, t("collections")), add),
      tables.length ? this.grid : emptyState({ icon: "table", title: t("section_empty"), text: t("tables_drop_schema") }),
      tables.length ? el("p", { class: "bt-hint text-muted" }, t("tables_hint")) : null,
      this.rulesStrip(),
    );
  }

  chosen(c) {
    const s = this.b.sel;
    if (s?.kind === "collection") return s.id === c.id;
    return s?.kind === "form" && this.store.forms.get(s.id)?.collection_id === c.id;
  }

  card(c) {
    const { b, store } = this;
    const schema = store.schemaOf(c);
    const chosen = this.chosen(c);
    const chips = [
      ...c.processes.map((p) => chip("process", detailTitle(store, p.process))),
      ...(c.actions ?? []).map((a) => chip("action", detailTitle(store, a.action))),
      ...store.formsOf(c.id).map((f) => chip("form", f.name, () => b.select({ kind: "form", id: f.id }), b.sel?.kind === "form" && b.sel.id === f.id)),
    ];
    return el(
      "div",
      {
        class: `bt-card${chosen ? " is-selected" : ""}`,
        role: "button",
        tabindex: "0",
        "aria-current": chosen ? "true" : null,
        dataset: { id: c.id },
        onclick: () => b.select({ kind: "collection", id: c.id }),
        onkeydown: (e) => (e.key === "Enter" || e.key === " ") && e.target === e.currentTarget && (e.preventDefault(), b.select({ kind: "collection", id: c.id })),
      },
      el("div", { class: "bt-card-head" }, icon("table", "bt-icon"), el("span", { class: "bt-name" }, c.name)),
      el("div", { class: "bt-sub text-muted" }, [c.own ? t("own_table") : title(schema?.title) || c.schema, t("fields_n", { n: store.fieldsOf(c.id).length })].join(" · ")),
      chips.length ? el("ul", { class: "bt-chips" }, chips) : null,
    );
  }

  rulesStrip() {
    const { b, store } = this;
    const rows = store.rulesIn(b.id).map((r) => ({ r, name: title(store.ruleDefs.get(r.rule)?.title) || r.rule }));
    rows.sort((x, y) => x.name.localeCompare(y.name));
    const chosen = (r) => b.sel?.kind === "rule" && b.sel.id === r.id;
    this.strip = el(
      "section",
      { class: "bt-rules", "aria-label": t("rules") },
      el("h3", { class: "bt-title" }, t("rules")),
      el(
        "ul",
        { class: "bt-rule-list" },
        rows.map(({ r, name }) =>
          el("li", {}, el("button", { type: "button", class: `bt-rule${chosen(r) ? " is-selected" : ""}`, "aria-current": chosen(r) ? "true" : null, onclick: () => b.select({ kind: "rule", id: r.id }) }, icon("rule", "bt-icon"), el("span", {}, name), statusBadge(r))),
        ),
      ),
      el("p", { class: "bt-drop text-muted" }, store.rules ? t("rules_drop") : t("loading")),
    );
    return this.strip;
  }

  newTable(schema = null) {
    const { app } = this.b;
    return createCollection(app, this.b.id, { ...(schema ? { schema } : {}), onMade: (c) => this.b.select({ kind: "collection", id: c.id }) });
  }

  /** Does palette item `item` fit table `id`, and is it not on it already. */
  fits(item, id) {
    const c = this.store.collections.get(id);
    if (!c || !item.collections.includes(id)) return false;
    if (item.kind === "process") return !c.processes.some((p) => p.process === item.id);
    return !(c.actions ?? []).some((a) => a.action === item.id);
  }

  /** While a palette card is dragged: where it may go is lit, the rest dimmed. */
  mark(p) {
    const kind = p.item?.kind;
    if (!this.node.isConnected || !kind) return;
    for (const card of this.node.querySelectorAll(".bt-card")) {
      const on = ON_TABLE.has(kind) && this.fits(p.item, card.dataset.id);
      card.classList.toggle("is-fit", on);
      card.classList.toggle("is-dim", !on);
    }
    this.strip?.classList.toggle("is-fit", kind === "rule");
    this.node.classList.toggle("is-fit", kind === "schema");
  }

  unmark() {
    this.clear();
    this.node.classList.remove("is-fit");
    this.node.querySelectorAll(".is-fit, .is-dim").forEach((n) => n.classList.remove("is-fit", "is-dim"));
  }

  over(p, x, y) {
    this.clear();
    if (p.type !== "palette") return null;
    const kind = p.item.kind;
    const under = document.elementFromPoint(x, y);
    if (ON_TABLE.has(kind)) {
      const card = under?.closest(".bt-card");
      if (!card || !this.fits(p.item, card.dataset.id)) return null;
      card.classList.add("is-target");
      return { table: card.dataset.id };
    }
    if (kind === "rule") {
      if (!this.strip?.contains(under)) return null;
      this.strip.classList.add("is-target");
      return { rule: true };
    }
    if (kind === "schema" && !under?.closest(".bt-card, .bt-rules")) {
      this.node.classList.add("is-over");
      return { schema: true };
    }
    return null;
  }

  clear() {
    this.node.classList.remove("is-over");
    this.node.querySelectorAll(".is-target").forEach((n) => n.classList.remove("is-target"));
  }

  async drop(p, hint) {
    const { b, store } = this;
    const { item } = p;
    if (hint.schema) return this.newTable(item.id);
    if (hint.rule) {
      const row = store.rulesIn(b.id).find((r) => r.rule === item.id);
      return row ? (b.select({ kind: "rule", id: row.id }), toast(t("rule_on_already"))) : enableRule(b, item.id);
    }
    const c = store.collections.get(hint.table);
    if (!c) return null;
    b.select({ kind: "collection", id: c.id });
    if (item.kind === "process") {
      const next = await attachProcess(store, c, item.id);
      if (next) toast(t("process_attached", { process: detailTitle(store, item.id), table: c.name }));
      return next;
    }
    return attachAction(b, c, item.id);
  }
}

/** A process, action or form on a table card; a form chip chooses the form. */
function chip(mark, text, choose = null, chosen = false) {
  const inner = [icon(mark), el("span", {}, text)];
  if (!choose) return el("li", { class: "bt-chip" }, inner);
  return el("li", {}, el("button", { type: "button", class: `bt-chip bt-chip-button${chosen ? " is-selected" : ""}`, onclick: (e) => (e.stopPropagation(), choose()) }, inner));
}

/** A new own form of a collection, chosen right away. */
export function newForm(b, collId) {
  return nameDialog(t("form_new"), "", async (name) => {
    const f = await createForm(b.store, collId, name);
    if (f) b.select({ kind: "form", id: f.id });
  });
}
