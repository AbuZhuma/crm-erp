// Access (`/w/{ws}/access`): role assignments, single grants and visibility rules as tables
// with a filter by member or position and by object. Only for `access.manage`; others
// see a link to ask why they have the access they have.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { formatDateTime } from "../../core/format.js";
import { confirmDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { tabs } from "../../ui/tabs.js";
import { toast } from "../../ui/toast.js";
import { atomLabel, effectBadge, loadOrg, roleName, scopeLabel, scopeOptions, subjectLabel, subjectOptions, table } from "./org.js";
import { addAssignment, addGrant, addRule } from "./access-dialogs.js";
import { icon } from "../../ui/icon.js";

const TABS = ["assignments", "grants", "visibility"];

export class AccessScreen {
  constructor(app, params, query) {
    this.app = app;
    this.tab = "assignments";
    this.who = null;
    this.where = null;
    this.tabsNode = el("div", { class: "people-tabs" });
    this.filters = el("div", { class: "people-filters" });
    this.list = el("div", { class: "people-list" });
    fill(app.body, el("div", { class: "people" }, el("div", { class: "people-bar" }, this.tabsNode, this.filters), this.list));
    this.update(query);
    this.load();
    // People, positions and access changed by someone else: read them again.
    this.off = app.store.on("members", () => this.load());
  }

  same() {
    return true;
  }

  update(query) {
    const tab = query?.get("tab");
    if (TABS.includes(tab)) this.tab = tab;
    this.app.setTitle(t("access"));
    this.draw();
  }

  get store() {
    return this.app.store;
  }

  async load() {
    const { store } = this;
    if (!store.canWorkspace("access.manage")) return this.draw();
    try {
      const [org, all] = await Promise.all([loadOrg(store), api.get(store.path("/access"))]);
      this.org = org;
      this.all = all;
      this.error = null;
    } catch (e) {
      this.error = errorText(e);
    }
    this.draw();
  }

  drawActions() {
    const explain = el("a", { class: "btn", href: `/w/${this.store.ws.id}/access/explain` }, t("explain"));
    const add = { assignments: addAssignment, grants: addGrant, visibility: addRule }[this.tab];
    const label = { assignments: t("assignment_new"), grants: t("grant_new"), visibility: t("rule_new") }[this.tab];
    const can = this.org && this.store.canWorkspace("access.manage") && !this.store.archived;
    fill(this.app.actions, explain, can ? el("button", { type: "button", class: "btn btn-primary", onclick: () => add(this.app, this.org, () => this.load()) }, icon("plus"), label) : null);
  }

  draw() {
    this.drawActions();
    if (!this.store.canWorkspace("access.manage")) {
      fill(this.tabsNode);
      fill(this.filters);
      return fill(this.list, el("div", { class: "empty-state" }, el("h2", {}, t("access_denied")), el("p", { class: "text-muted" }, t("access_denied_text"))));
    }
    if (this.error) return fill(this.list, el("p", { class: "message message-error" }, this.error));
    if (!this.org) return fill(this.list, el("p", { class: "text-muted" }, t("loading")));
    const count = (k) => this.all[k].length;
    fill(this.tabsNode, tabs(TABS.map((k) => ({ id: k, label: `${t(`access_${k}`)} · ${count(k)}` })), this.tab, { label: t("access"), onPick: (k) => ((this.tab = k), this.app.router.setQuery({ tab: k === "assignments" ? null : k }), this.draw()) }));
    this.drawFilters();
    fill(this.list, this[this.tab]());
  }

  drawFilters() {
    const who = new Select({ options: subjectOptions(this.org), value: this.who, label: t("filter_who"), empty: t("filter_who"), onChange: (v) => ((this.who = v), this.draw()) });
    const where = this.tab === "visibility" ? null : new Select({ options: scopeOptions(this.store), value: this.where, label: t("filter_where"), empty: t("filter_where"), onChange: (v) => ((this.where = v), this.draw()) });
    fill(this.filters, who.node, where?.node);
  }

  /** Subjects that count for the filter: a member also through their positions. */
  subjects() {
    if (!this.who) return null;
    const set = new Set([this.who]);
    const [kind, id] = this.who.split(":");
    if (kind === "member") for (const p of this.org.members.get(id)?.positions ?? []) set.add(`position:${p}`);
    return set;
  }

  pick(items, scopeKey = "scope") {
    const subjects = this.subjects();
    return items.filter((x) => (!subjects || subjects.has(x.subject)) && (!this.where || x[scopeKey] === this.where));
  }

  at(iso) {
    const { lang, tz } = this.app.ctx;
    return iso ? formatDateTime(iso, lang, tz) : "";
  }

  removeButton(kind, item, what) {
    if (this.store.archived) return null;
    const run = async () => {
      if (!(await confirmDialog(t("access_remove"), t("access_remove_text", { what }), { confirm: t("delete"), danger: true }))) return;
      try {
        await api.del(this.store.path(`/${kind}/${item.id}`));
        await this.load();
      } catch (e) {
        toast(errorText(e), { kind: "error" });
      }
    };
    return { cls: "table-actions", node: el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("delete"), title: t("delete"), onclick: run }, icon("close")) };
  }

  assignments() {
    const rows = this.pick(this.all.assignments).map((a) => [roleName(this.org, a.role), subjectLabel(this.org, a.subject), scopeLabel(this.store, a.scope), this.at(a.created_at), this.removeButton("assignments", a, roleName(this.org, a.role))]);
    return table([t("role"), t("subject"), t("scope"), t("since"), ""], rows, t("access_none"));
  }

  grants() {
    const rows = this.pick(this.all.grants).map((g) => [el("span", { title: g.permission }, atomLabel(g.permission)), subjectLabel(this.org, g.subject), scopeLabel(this.store, g.scope), effectBadge(g.effect), this.at(g.created_at), this.removeButton("grants", g, atomLabel(g.permission))]);
    return table([t("permission"), t("subject"), t("scope"), t("effect"), t("since"), ""], rows, t("access_none"));
  }

  visibility() {
    const rows = this.pick(this.all.visibility, "target").map((v) => [subjectLabel(this.org, v.subject), subjectLabel(this.org, v.target), effectBadge(v.effect), this.at(v.created_at), this.removeButton("visibility", v, subjectLabel(this.org, v.target))]);
    return table([t("rule_who"), t("rule_whom"), t("effect"), t("since"), ""], rows, t("access_none"));
  }

  destroy() {
    this.off();
  }
}
