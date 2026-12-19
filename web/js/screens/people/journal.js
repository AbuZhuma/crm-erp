// The journal of the workspace (`/w/{ws}/journal`): who changed what and when, newest
// first, with a filter by kind of thing and by author. The server leaves out what the
// reader may not see. Journal numbers go without gaps, so older entries are read in
// windows below the oldest one shown.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { formatDateTime } from "../../core/format.js";
import { Select } from "../../ui/select.js";
import { atomLabel } from "./org.js";
import { viaBadge } from "../via.js";

const WINDOW = 300;
const ENTITIES = ["record", "section", "collection", "page", "form", "member", "position", "role", "assignment", "grant", "visibility_rule", "rule", "workspace"];

export class JournalScreen {
  constructor(app) {
    this.app = app;
    this.items = [];
    this.lowest = null;
    this.entity = null;
    this.actor = null;
    this.filters = el("div", { class: "people-filters" });
    this.list = el("ol", { class: "journal" });
    this.more = el("div", { class: "journal-more" });
    fill(app.body, el("div", { class: "people" }, el("div", { class: "people-bar" }, this.filters), el("div", { class: "people-list" }, this.list, this.more)));
    app.setTitle(t("journal"));
    fill(app.actions);
    this.drawFilters();
    this.start();
  }

  same() {
    return true;
  }

  update() {}

  get store() {
    return this.app.store;
  }

  /** The newest window: the workspace's last number first, then the entries below it. */
  async start() {
    try {
      const head = await api.get(this.store.path("/changes"), [["since", "0"], ["limit", "1"]]);
      this.lowest = head.last_seq;
      await this.older();
    } catch (e) {
      fill(this.list, el("li", { class: "message message-error" }, errorText(e)));
    }
  }

  async older() {
    if (this.lowest <= 0) return this.draw();
    const since = Math.max(0, this.lowest - WINDOW);
    fill(this.more, el("span", { class: "text-muted" }, t("loading")));
    try {
      const page = await api.get(this.store.path("/changes"), [["since", String(since)], ["limit", String(WINDOW)]]);
      this.items.push(...page.items.filter((c) => c.seq <= this.lowest).reverse());
      this.lowest = since;
    } catch (e) {
      fill(this.more, el("span", { class: "field-error" }, errorText(e)));
      return;
    }
    this.draw();
  }

  drawFilters() {
    const entity = new Select({ options: ENTITIES.map((e) => ({ id: e, label: t(`ent_${e}`) })), value: this.entity, label: t("journal_kind"), empty: t("journal_kind"), onChange: (v) => ((this.entity = v), this.draw()) });
    const actor = new Select({ options: [...this.store.members.values()].map((m) => ({ id: m.id, label: m.username, hint: m.public_id })), value: this.actor, label: t("journal_actor"), empty: t("journal_actor"), onChange: (v) => ((this.actor = v), this.draw()) });
    fill(this.filters, entity.node, actor.node);
  }

  draw() {
    const shown = this.items.filter((c) => (!this.entity || c.entity === this.entity) && (!this.actor || c.actor === this.actor));
    fill(this.list, shown.length ? shown.map((c) => this.row(c)) : el("li", { class: "text-muted" }, this.lowest > 0 ? t("journal_none_yet") : t("journal_none")));
    fill(this.more, this.lowest > 0 ? el("button", { type: "button", class: "btn", onclick: () => this.older() }, t("journal_older")) : null);
  }

  row(c) {
    const { lang, tz } = this.app.ctx;
    return el(
      "li",
      { class: `journal-item journal-${c.op}` },
      el("span", { class: "journal-at text-muted" }, formatDateTime(c.at, lang, tz)),
      el("span", { class: "journal-who" }, this.store.memberName(c.actor)),
      el("span", { class: "journal-what" }, `${t(`jop_${c.op}`)} · ${t(`ent_${c.entity}`)}`),
      this.subject(c),
      viaBadge(this.store, c),
      this.changed(c),
    );
  }

  /** What the entry is about, as a link when there is a place to open it. */
  subject(c) {
    const { store } = this;
    const v = c.after ?? c.before ?? {};
    const base = `/w/${store.ws.id}`;
    const link = (href, text) => el("a", { class: "journal-subject", href }, text || c.entity_id.slice(0, 8));
    if (c.entity === "record") {
      const coll = store.collections.get(c.collection_id);
      const tf = coll && store.titleField(coll.id);
      const name = (tf && v[tf.source]?.[tf.id]) || c.entity_id.slice(0, 8);
      return coll ? link(`${base}/s/${coll.section_id}?c=${coll.id}&record=${c.entity_id}`, `${coll.name} · ${name}`) : el("span", {}, name);
    }
    if (c.entity === "section") return store.sections.has(c.entity_id) ? link(`${base}/s/${c.entity_id}`, v.name) : el("span", {}, v.name ?? "");
    if (c.entity === "collection") {
      const coll = store.collections.get(c.entity_id);
      const name = coll ? link(`${base}/s/${coll.section_id}?c=${coll.id}`, v.name ?? coll.name) : el("span", {}, v.name ?? "");
      if (!c.op.startsWith("action_")) return name;
      const action = title(store.actionDefs.get(c.meta?.action)?.title) || c.meta?.action || "";
      return el("span", {}, name, ` · ${action}`);
    }
    if (c.entity === "page") {
      // A change keeps only what changed: the name and place come from the page as it is.
      const page = store.pages.get(c.entity_id);
      const section = v.section_id ?? page?.section_id;
      const name = v.name ?? page?.name;
      return section && store.sections.has(section) ? link(`${base}/s/${section}?page=${c.entity_id}`, name) : el("span", {}, name ?? "");
    }
    if (c.entity === "form") return el("span", {}, v.name ?? store.forms.get(c.entity_id)?.name ?? "");
    if (c.entity === "member") return el("span", {}, v.user?.username ?? store.memberName(c.entity_id));
    if (c.entity === "grant") return el("span", {}, atomLabel(v.permission ?? ""));
    if (c.entity === "rule") {
      const name = title(store.ruleDefs.get(c.meta?.rule)?.title) || c.meta?.rule || "";
      return store.sections.has(c.meta?.section) ? link(`${base}/s/${c.meta.section}/build`, name) : el("span", {}, name);
    }
    return el("span", {}, v.name ?? "");
  }

  /** For a change: the names of what changed. */
  changed(c) {
    if (c.op !== "update" || !c.before || !c.after) return null;
    const keys = (o) => ({ ...(o.fields ?? {}), ...(o.extra ?? {}), ...Object.fromEntries(Object.entries(o).filter(([k]) => !["fields", "extra", "revision", "updated_at", "updated_by"].includes(k))) });
    const before = keys(c.before);
    const after = keys(c.after);
    const diff = Object.keys(after).filter((k) => JSON.stringify(before[k]) !== JSON.stringify(after[k]));
    return diff.length ? el("span", { class: "journal-keys text-muted" }, diff.join(", ")) : null;
  }

  destroy() {}
}
