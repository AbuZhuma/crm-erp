// The links of a section (`/w/{ws}/s/{section}/links`, docs/085): the builder with the
// scheme of how its tables are tied in the middle instead of the page. A table's «●»
// dragged onto another table makes a reference field; a click on a card or a line opens
// its settings on the right, the same as in the builder.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { actionList } from "../../ui/action-list.js";
import { openDialog } from "../../ui/dialog.js";
import { icon } from "../../ui/icon.js";
import { toast } from "../../ui/toast.js";
import { BuilderScreen } from "../builder/builder.js";
import { drawProps, prop, propsTitle } from "../builder/props.js";
import { makeTable } from "../builder/actions.js";
import { tableView } from "../builder/place.js";
import { insertBlock } from "../builder/ops.js";
import { change, idFromTitle, remove as removeExtra } from "../user-fields.js";
import { remove as removeOwn } from "../own-fields.js";
import { nameDialog } from "../workspace-dialogs.js";
import { fieldsOf, refTargets } from "./links-graph.js";
import { LinksView } from "./links-view.js";

export class LinksScreen extends BuilderScreen {
  get readOnly() {
    return Boolean(this.lock?.other);
  }

  update() {
    const { store } = this;
    const section = this.section;
    if (!section || !store.canSection("section.configure", this.id) || store.archived) return super.update();
    this.app.setTitle(t("links_of", { name: section.name }));
    const base = `/w/${store.ws.id}/s/${this.id}`;
    fill(
      this.app.actions,
      this.lock?.note(),
      el("button", { type: "button", class: "btn btn-primary", onclick: () => this.newTable() }, icon("plus"), t("collection_new")),
      el("a", { class: "btn", href: `${base}/build` }, icon("builder"), t("builder")),
      el("a", { class: "btn", href: base }, icon("external"), t("builder_open")),
    );
    this.view ??= new LinksView(this);
    if (!this.main.isConnected) fill(this.app.body, el("div", { class: "builder is-links" }, this.main, this.props));
    if (!this.exists(this.sel)) this.sel = null;
    this.draw();
  }

  exists(sel) {
    if (sel?.kind !== "link") return super.exists(sel);
    return fieldsOf(this.store, this.store.collections.get(sel.coll) ?? { fields: [] }).some((f) => f.id === sel.field);
  }

  draw() {
    if (!this.view || this.holds) return void (this.pending = true);
    this.pending = false;
    for (const col of [this.main, this.props]) col.inert = this.readOnly;
    if (this.main.firstChild !== this.view.node) fill(this.main, this.view.node);
    this.view.draw();
    fill(this.props, this.drawSide());
  }

  drawSide() {
    const head = el("h2", { class: "builder-head" }, t("properties"));
    if (this.sel?.kind === "link") return [head, this.linkProps()];
    if (!this.sel) return [head, el("p", { class: "text-muted" }, t("lk_side_hint"))];
    return drawProps(this);
  }

  /** What the palette would show is not needed here. */
  async refresh() {
    try {
      this.items = await api.get(this.store.path(`/sections/${this.id}/compatible`));
    } catch (e) {
      this.items = { error: errorText(e) };
    }
  }

  /** A new empty table: on the scheme and at the end of the section's page. */
  async newTable() {
    const { store } = this;
    try {
      const taken = new Set(store.collectionsIn(this.id).map((c) => c.name));
      let name = t("collection_new");
      for (let n = 2; taken.has(name); n++) name = `${t("collection_new")} ${n}`;
      const c = await makeTable(store, this.id, name);
      const page = store.pagesIn(this.id).length ? await this.ensurePage() : null;
      const view = tableView(store, c);
      if (page && view) await insertBlock(store, page, page.blocks.length, { view: view.id, collection: c.id });
      this.nameNext = c.id;
      this.select({ kind: "collection", id: c.id });
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }

  /** A link from table `fromId` to table `toId`: a reference field, its name asked first. */
  async linkTo(fromId, toId) {
    const { store } = this;
    const from = store.collections.get(fromId);
    const to = store.collections.get(toId);
    if (!from || !to) return;
    const name = el("input", { class: "input input-wide", maxlength: "100", value: to.name, autofocus: true, "aria-label": t("name") });
    const error = el("p", { class: "field-error", role: "alert" });
    await openDialog({
      title: t("lk_new_title"),
      body: el("div", { class: "form" }, el("p", {}, t("lk_new_text", { from: from.name, to: to.name })), el("label", { class: "field" }, el("span", { class: "field-label" }, t("lk_new_name", { from: from.name })), name), error),
      actions: [
        { label: t("cancel") },
        {
          label: t("lk_make"),
          primary: true,
          run: async () => {
            const text = name.value.trim();
            if (!text) return (error.textContent = t("v_required")), false;
            const now = store.collections.get(fromId);
            const field = { type: "core.ref", title: text, required: false, target: to.schema };
            if (!now.own) field.id = idFromTitle(text);
            try {
              const next = await api.post(store.path(`/collections/${fromId}/fields`), { revision: now.revision, field });
              store.putCollection(next);
              await store.refreshRights();
              const made = fieldsOf(store, next).find((f) => f.type === "core.ref" && f.target === to.schema && title(f.title) === text);
              if (made) this.select({ kind: "link", coll: fromId, field: made.id });
            } catch (e) {
              error.textContent = errorText(e);
              return false;
            }
          },
        },
      ],
    });
  }

  /** A link chosen: which field of which table points where, to rename or take away. */
  linkProps() {
    const { app, store } = this;
    const c = store.collections.get(this.sel.coll);
    const f = fieldsOf(store, c).find((x) => x.id === this.sel.field);
    const targets = refTargets(store, this.id, f).map((x) => x.name).join(", ");
    const removeIt = () => (c.own ? removeOwn(app, c.id, f) : removeExtra(app, c.id, f));
    return el(
      "div",
      { class: "props" },
      propsTitle("link", t("lk_link"), title(f.title)),
      prop(t("lk_from"), c.name),
      prop(t("lk_to"), targets),
      el("p", { class: "text-muted props-note" }, t("lk_link_text", { from: c.name, to: targets })),
      f.locked
        ? el("p", { class: "text-muted props-note" }, t("lk_locked"))
        : actionList([
            { label: t("rename"), run: () => nameDialog(t("rename"), title(f.title), (n) => change(app, c.id, f.id, { title: n })) },
            { label: t("lk_open_table"), run: () => this.select({ kind: "collection", id: c.id }) },
            { label: t("lk_remove"), danger: true, run: removeIt },
          ]),
    );
  }
}
