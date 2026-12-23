// Positions (`/w/{ws}/positions`): the tree of the organisation on the left, the chosen
// position on the right with the members who hold it. Who sees whose records follows
// this tree (docs/006), so it changes only with `positions.manage`.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { confirmDialog, openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { nameDialog } from "../workspace-dialogs.js";
import { actionList } from "../../ui/action-list.js";
import { loadOrg, positionName, positionTree } from "./org.js";
import { icon } from "../../ui/icon.js";

export class PositionsScreen {
  constructor(app, params, query) {
    this.app = app;
    this.tree = el("nav", { class: "split-list", "aria-label": t("positions") });
    this.detail = el("section", { class: "split-detail" });
    fill(app.body, el("div", { class: "split" }, this.tree, this.detail));
    this.update(query);
    this.load();
    // People, positions and access changed by someone else: read them again.
    this.off = app.store.on("members", () => this.load());
  }

  same() {
    return true;
  }

  update(query) {
    this.chosen = query?.get("p") ?? this.chosen ?? null;
    this.app.setTitle(t("positions"));
    this.draw();
  }

  get store() {
    return this.app.store;
  }

  can() {
    return this.store.canWorkspace("positions.manage") && !this.store.archived;
  }

  async load() {
    try {
      this.org = await loadOrg(this.store);
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    }
    this.draw();
  }

  /** A command, then everything read again: a move or archive changes the tree. */
  async change(send, then = null) {
    try {
      const p = await send();
      await this.load();
      if (then) then(p);
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  }

  choose(id) {
    this.chosen = id;
    this.app.router.setQuery({ p: id });
    this.draw();
  }

  create(parentId) {
    return nameDialog(parentId ? t("position_new_sub") : t("position_new"), "", async (name) => {
      const p = await api.post(this.store.path("/positions"), { name, parent_id: parentId });
      await this.load();
      this.choose(p.id);
    });
  }

  draw() {
    fill(this.app.actions, this.org && this.can() ? el("button", { type: "button", class: "btn btn-primary", onclick: () => this.create(null) }, icon("plus"), t("position")) : null);
    if (this.error) return fill(this.tree, el("p", { class: "message message-error" }, this.error));
    if (!this.org) return fill(this.tree, el("p", { class: "text-muted" }, t("loading")));
    const list = positionTree(this.org);
    const archived = [...this.org.positions.values()].filter((p) => p.archived_at);
    fill(
      this.tree,
      list.length
        ? el(
            "ul",
            { class: "split-items" },
            list.map((p) => el("li", {}, el("button", { type: "button", class: `split-item depth-${Math.min(p.depth, 6)}${p.id === this.chosen ? " is-selected" : ""}`, "aria-current": p.id === this.chosen ? "true" : null, onclick: () => this.choose(p.id) }, el("span", {}, p.name), el("span", { class: "text-muted" }, String(this.holders(p.id).length))))),
          )
        : el("p", { class: "text-muted" }, t("positions_none")),
      archived.length
        ? el("details", { class: "split-archived" }, el("summary", {}, t("archived_n", { n: archived.length })), el("ul", { class: "split-items" }, archived.map((p) => el("li", { class: "split-archived-row" }, el("span", {}, p.name), this.can() ? el("button", { type: "button", class: "btn btn-small", onclick: () => this.change(() => api.post(this.store.path(`/positions/${p.id}/restore`), {})) }, t("restore")) : null))))
        : null,
    );
    this.drawDetail();
  }

  holders(id) {
    return [...this.org.members.values()].filter((m) => m.status === "active" && m.positions.includes(id));
  }

  drawDetail() {
    const p = this.org?.positions.get(this.chosen);
    if (!p || p.archived_at) return fill(this.detail, el("p", { class: "text-muted" }, this.org ? t("position_choose") : ""));
    const holders = this.holders(p.id);
    fill(
      this.detail,
      el("h2", { class: "props-title" }, p.name),
      el("p", { class: "text-muted" }, p.parent_id ? t("position_under", { name: positionName(this.org, p.parent_id) }) : t("position_top")),
      el("h3", { class: "props-sub" }, t("position_holders")),
      holders.length ? el("ul", { class: "plain-list" }, holders.map((m) => el("li", {}, m.user.username, " ", el("span", { class: "text-muted" }, m.user.public_id)))) : el("p", { class: "text-muted" }, t("position_empty")),
      this.can()
        ? actionList([
            { label: t("position_new_sub"), icon: "plus", run: () => this.create(p.id) },
            { label: t("rename"), run: () => nameDialog(t("rename"), p.name, (name) => this.change(() => api.patch(this.store.path(`/positions/${p.id}`), { revision: p.revision, name }))) },
            { label: t("move"), run: () => this.moveDialog(p) },
            { label: t("position_archive"), danger: true, run: () => this.archive(p) },
          ])
        : null,
    );
  }

  async moveDialog(p) {
    // Not under itself or its own subordinates.
    const inside = new Set([p.id]);
    for (const x of positionTree(this.org)) if (x.parent_id && inside.has(x.parent_id)) inside.add(x.id);
    const options = positionTree(this.org)
      .filter((x) => !inside.has(x.id))
      .map((x) => ({ id: x.id, label: `${"· ".repeat(x.depth)}${x.name}` }));
    const parent = new Select({ options, value: p.parent_id, empty: t("position_top"), label: t("position_parent") });
    await openDialog({
      title: t("move"),
      body: el("label", { class: "field" }, el("span", { class: "field-label" }, t("position_parent")), parent.node),
      actions: [{ label: t("cancel") }, { label: t("move"), primary: true, run: () => this.change(() => api.patch(this.store.path(`/positions/${p.id}`), { revision: p.revision, parent_id: parent.value })) }],
    });
  }

  async archive(p) {
    if (!(await confirmDialog(t("position_archive"), t("position_archive_text", { name: p.name }), { confirm: t("position_archive"), danger: true }))) return;
    this.change(() => api.post(this.store.path(`/positions/${p.id}/archive`), {}), () => this.choose(null));
  }

  destroy() {
    this.off();
  }
}
