// Members of the workspace (`/w/{ws}/people`): who is in, who is invited, who left, with
// their positions. Invite, set positions, revoke, remove, leave and hand over are in
// member-dialogs.js, invitation links in invite-links.js; each button shows only to
// those whose rights allow it.

import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { formatDateTime } from "../../core/format.js";
import { menuButton } from "../../ui/menu.js";
import { tabs } from "../../ui/tabs.js";
import { loadOrg, positionName, table } from "./org.js";
import { inviteDialog, leaveDialog, positionsDialog, removeDialog, revokeInvitation, transferDialog } from "./member-dialogs.js";
import { linkDialog, linksSection, loadLinks } from "./invite-links.js";
import { icon } from "../../ui/icon.js";

const GROUPS = {
  active: ["active"],
  invited: ["invited"],
  former: ["expired", "declined", "revoked", "left", "removed"],
};

export class MembersScreen {
  constructor(app, params, query) {
    this.app = app;
    this.group = "active";
    this.q = "";
    this.list = el("div", { class: "people-list" });
    this.tabs = el("div", { class: "people-tabs" });
    this.search = el("input", { class: "input", type: "search", placeholder: t("search"), "aria-label": t("search"), oninput: () => ((this.q = this.search.value.trim().toLowerCase()), this.draw()) });
    fill(app.body, el("div", { class: "people" }, el("div", { class: "people-bar" }, this.tabs, this.search), this.list));
    this.update(query);
    this.load();
    // People, positions and access changed by someone else: read them again.
    this.off = app.store.on("members", () => this.load());
  }

  same() {
    return true;
  }

  update(query) {
    const g = query?.get("show");
    if (g && GROUPS[g]) this.group = g;
    this.app.setTitle(t("members"));
    this.draw();
  }

  get store() {
    return this.app.store;
  }

  async load() {
    try {
      [this.org, this.links] = await Promise.all([loadOrg(this.store), loadLinks(this.store)]);
      this.error = null;
      this.share();
    } catch (e) {
      this.error = errorText(e);
    }
    this.draw();
  }

  /** Names of members everywhere else (tables, history) follow what was just read. */
  share() {
    for (const m of this.org.members.values()) this.store.members.set(m.id, { id: m.id, public_id: m.user.public_id, username: m.user.username, owner: m.owner });
  }

  drawActions() {
    const { store } = this;
    const live = !store.archived;
    fill(
      this.app.actions,
      live && this.org && !store.mine.owner ? el("button", { type: "button", class: "btn", onclick: () => leaveDialog(this.app, this.org) }, t("leave")) : null,
      live && this.org && store.canWorkspace("members.invite") ? el("button", { type: "button", class: "btn", onclick: () => linkDialog(this.app, this.org, () => this.load()) }, icon("link"), t("invite_link")) : null,
      live && this.org && store.canWorkspace("members.invite") ? el("button", { type: "button", class: "btn btn-primary", onclick: () => inviteDialog(this.app, this.org, () => this.load()) }, icon("plus"), t("invite")) : null,
    );
  }

  draw() {
    this.drawActions();
    if (this.error) return fill(this.list, el("p", { class: "message message-error" }, this.error));
    if (!this.org) return fill(this.list, el("p", { class: "text-muted" }, t("loading")));
    const all = [...this.org.members.values()];
    const count = (g) => all.filter((m) => GROUPS[g].includes(m.status)).length;
    fill(this.tabs, tabs(Object.keys(GROUPS).map((g) => ({ id: g, label: `${t(`members_${g}`)} · ${count(g)}` })), this.group, { label: t("members"), onPick: (g) => ((this.group = g), this.app.router.setQuery({ show: g === "active" ? null : g }), this.draw()) }));
    const shown = all
      .filter((m) => GROUPS[this.group].includes(m.status))
      .filter((m) => !this.q || m.user.username.toLowerCase().includes(this.q) || m.user.public_id.toLowerCase().includes(this.q))
      .sort((a, b) => Number(b.owner) - Number(a.owner) || a.user.username.localeCompare(b.user.username));
    const { lang, tz } = this.app.ctx;
    const at = (iso) => (iso ? formatDateTime(iso, lang, tz) : "");
    const rows = shown.map((m) => [
      el("div", { class: "member-cell" }, el("span", { class: "member-name" }, m.user.username), el("span", { class: "text-muted member-id" }, m.user.public_id), m.owner ? el("span", { class: "badge badge-owner" }, t("ws_owner")) : null, m.id === this.store.mine.member_id ? el("span", { class: "text-muted" }, t("you")) : null),
      el("span", { class: `badge badge-status-${m.status}` }, t(`status_${m.status}`)),
      m.positions.map((p) => positionName(this.org, p)).join(", "),
      at(m.status === "invited" ? m.invited_at : m.left_at ?? m.joined_at),
      { cls: "table-actions", node: this.menu(m) },
    ]);
    const links = this.group === "invited" ? linksSection(this.app, this.org, this.links, () => this.load()) : null;
    fill(this.list, table([t("member"), t("status"), t("positions"), t("since"), ""], rows, this.q ? t("nothing_found") : t(`members_none_${this.group}`)), links);
  }

  menu(m) {
    const { store, app, org } = this;
    if (store.archived) return null;
    const me = store.mine.member_id;
    const done = () => this.load();
    const items = [];
    if (m.status === "active") {
      if (store.canWorkspace("members.manage")) items.push({ label: t("member_positions_short"), run: () => positionsDialog(app, org, m, done) });
      if (store.canWorkspace("access.manage") || m.id === me) items.push({ label: t("explain"), run: () => app.router.go(`/w/${store.ws.id}/access/explain?member=${m.id}`) });
      if (store.mine.owner && m.id !== me) items.push({ label: t("transfer"), run: () => transferDialog(app, m, done) });
      if (store.canWorkspace("members.manage") && !m.owner && m.id !== me) items.push("-", { label: t("member_remove"), danger: true, run: () => removeDialog(app, org, m, done) });
    }
    if (m.status === "invited" && store.canWorkspace("members.invite")) items.push({ label: t("invite_revoke"), danger: true, run: () => revokeInvitation(app, m, done) });
    return items.length ? menuButton(t("actions"), () => items) : null;
  }

  destroy() {
    this.off();
  }
}
