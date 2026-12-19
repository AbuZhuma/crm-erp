// "Why is there access" (`/w/{ws}/access/explain`): pick a member, a right and an object,
// or a record, and see every grant that matched, the one that won and why. The question
// lives in the address, so the record menu and a column header can link straight to it.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { Select } from "../../ui/select.js";
import { tabs } from "../../ui/tabs.js";
import { atomLabel, atoms, effectBadge, loadOrg, memberName, roleName, scopeLabel, scopeOptions, subjectLabel, table } from "./org.js";

export class ExplainScreen {
  constructor(app, params, query) {
    this.app = app;
    this.form = el("div", { class: "explain-form" });
    this.answer = el("div", { class: "explain-answer", "aria-live": "polite" });
    fill(app.body, el("div", { class: "people explain" }, this.form, this.answer));
    this.update(query);
    this.load();
  }

  same() {
    return true;
  }

  get store() {
    return this.app.store;
  }

  update(query) {
    const q = query ?? new URLSearchParams(location.search);
    this.q = {
      member: q.get("member") || this.store.mine.member_id,
      permission: q.get("permission") || "records.read",
      scope: q.get("scope") || "workspace",
      record: q.get("record") || null,
    };
    this.mode = this.q.record ? "record" : "permission";
    this.app.setTitle(t("explain"));
    fill(this.app.actions, this.store.canWorkspace("access.manage") ? el("a", { class: "btn", href: `/w/${this.store.ws.id}/access` }, t("access")) : null);
    this.drawForm();
    if (this.org) this.ask();
  }

  async load() {
    try {
      // Names of members, positions and roles; every member may read them.
      this.org = await loadOrg(this.store);
    } catch (e) {
      return fill(this.answer, el("p", { class: "message message-error" }, errorText(e)));
    }
    this.drawForm();
    this.ask();
  }

  /** Put the question into the address; the router answers it through `update`. */
  go(patch) {
    const q = { ...this.q, ...patch };
    const params = new URLSearchParams();
    if (q.member !== this.store.mine.member_id) params.set("member", q.member);
    if (this.mode === "record" && q.record) params.set("record", q.record);
    else {
      params.set("permission", q.permission);
      params.set("scope", q.scope);
    }
    this.app.router.go(`/w/${this.store.ws.id}/access/explain?${params}`, { replace: true });
  }

  drawForm() {
    const { store } = this;
    const field = (label, control) => el("div", { class: "field" }, el("span", { class: "field-label" }, label), control);
    // Only those who manage access may ask about others; the rest ask about themselves.
    const members = this.org ? [...this.org.members.values()].filter((m) => m.status === "active").map((m) => ({ id: m.id, label: m.user.username, hint: m.user.public_id })) : [];
    if (!members.some((m) => m.id === store.mine.member_id)) members.unshift({ id: store.mine.member_id, label: store.memberName(store.mine.member_id) });
    const member = new Select({ options: members, value: this.q.member, label: t("member"), allowClear: false, disabled: !store.canWorkspace("access.manage"), onChange: (v) => this.go({ member: v }) });
    const modes = tabs(
      [
        { id: "permission", label: t("explain_permission") },
        { id: "record", label: t("explain_record") },
      ],
      this.mode,
      { label: t("explain"), onPick: (m) => ((this.mode = m), this.drawForm(), this.go({})) },
    );
    let parts;
    if (this.mode === "record") {
      parts = [field(t("record"), el("p", { class: "props-value" }, this.q.record ? this.recordLabel() : t("explain_record_hint")))];
    } else {
      const narrowest = atoms(store).find((a) => a.id === this.q.permission)?.narrowest ?? "field";
      const atom = new Select({ options: atoms(store).map((a) => ({ id: a.id, label: atomLabel(a.id), hint: a.id })), value: this.q.permission, label: t("permission"), allowClear: false, onChange: (v) => this.go({ permission: v }) });
      const scope = new Select({ options: scopeOptions(store, narrowest), value: this.q.scope, label: t("scope"), allowClear: false, onChange: (v) => this.go({ scope: v }) });
      parts = [field(t("permission"), atom.node), field(t("scope"), scope.node)];
    }
    fill(this.form, modes, el("div", { class: "explain-fields" }, field(t("member"), member.node), parts));
  }

  recordLabel() {
    const node = el("span", {}, this.q.record.slice(0, 8));
    api
      .get(this.store.path(`/records/${this.q.record}`))
      .then((r) => {
        const tf = this.store.titleField(r.collection_id);
        const coll = this.store.collections.get(r.collection_id)?.name ?? "";
        node.textContent = `${coll} · ${(tf && r[tf.source]?.[tf.id]) || r.id.slice(0, 8)}`;
      })
      .catch(() => {});
    return node;
  }

  async ask() {
    if (this.mode === "record" && !this.q.record) return fill(this.answer);
    const params = [];
    if (this.q.member !== this.store.mine.member_id) params.push(["member", this.q.member]);
    if (this.mode === "record") params.push(["record", this.q.record]);
    else params.push(["permission", this.q.permission], ["scope", this.q.scope]);
    fill(this.answer, el("p", { class: "text-muted" }, t("loading")));
    try {
      const a = await api.get(this.store.path("/access/explain"), params);
      fill(this.answer, this.mode === "record" ? this.recordAnswer(a) : this.permissionAnswer(a, this.q.permission, this.q.scope));
    } catch (e) {
      fill(this.answer, el("p", { class: "message message-error" }, errorText(e)));
    }
  }

  verdict(yes, text) {
    return el("p", { class: `explain-verdict ${yes ? "is-yes" : "is-no"}` }, text);
  }

  /** Who: a member by name; positions and the role a grant came from, by name. */
  candidate(c) {
    const via = c.role ? `${t("role")}: ${roleName(this.org, c.role)}` : t("explain_direct");
    return [effectBadge(c.allow ? "allow" : "deny"), subjectLabel(this.org, c.subject), scopeLabel(this.store, c.scope), t(`explain_by_${c.by}`), via];
  }

  permissionAnswer(a, atom, scope) {
    const who = memberName(this.org, this.q.member);
    const head = t(a.allowed ? "explain_allowed" : "explain_denied", { who, what: atomLabel(atom), where: scopeLabel(this.store, scope) });
    return [
      this.verdict(a.allowed, head),
      el("p", {}, t(`explain_reason_${a.reason}`)),
      a.winner ? el("p", { class: "text-muted" }, t("explain_winner"), " ", subjectLabel(this.org, a.winner.subject), " · ", scopeLabel(this.store, a.winner.scope)) : null,
      el("h3", { class: "props-sub" }, t("explain_candidates")),
      table([t("effect"), t("subject"), t("scope"), t("explain_by"), t("explain_via")], a.candidates.map((c) => this.candidate(c)), t("explain_candidates_none")),
    ];
  }

  recordAnswer(a) {
    const who = memberName(this.org, this.q.member);
    const seen = a.owner_visible;
    return [
      this.verdict(a.visible, t(a.visible ? "explain_sees" : "explain_not_sees", { who })),
      el("h3", { class: "props-sub" }, t("explain_step_table")),
      this.verdict(a.collection.allowed, t(a.collection.allowed ? "explain_table_yes" : "explain_table_no")),
      el("p", { class: "text-muted" }, t(`explain_reason_${a.collection.reason}`)),
      el("h3", { class: "props-sub" }, t("explain_step_owner", { owner: this.store.memberName(a.owner) })),
      this.verdict(seen.visible, t(`seen_${seen.reason}`)),
      seen.reason === "rule" || seen.reason === "default" ? el("p", { class: "text-muted" }, t(seen.by_default ? "seen_default_yes" : "seen_default_no")) : null,
      seen.candidates.length ? table([t("effect"), t("rule_who"), t("rule_whom")], seen.candidates.map((c) => [effectBadge(c.allow ? "allow" : "deny"), subjectLabel(this.org, c.subject), subjectLabel(this.org, c.target)]), "") : null,
    ];
  }

  destroy() {}
}
