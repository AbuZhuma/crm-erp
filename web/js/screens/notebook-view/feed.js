// One part of a notebook block (docs/091): its texts one after another, each the same
// notebook as on the record's page (written at once, saved by itself), and on the left
// its records, a click scrolling to the text; the one in view is marked. Only records with
// a text are shown, and one just made here to be written. New records start in this part.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { icon } from "../../ui/icon.js";
import { Notebook } from "../notebook.js";
import { recordName, recordPath } from "../record-link.js";
import { filterParams, listAll, NONE } from "./settings.js";

const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export class Feed {
  /** `s`: the block's settings; `part`: an option of `s.by`, or NONE. */
  constructor(app, collId, s, part, { name, back, onNew }) {
    this.app = app;
    this.collId = collId;
    this.s = s;
    this.part = part;
    this.onNew = onNew;
    this.rows = [];
    this.entries = new Map();
    this.waitNew = false;
    this.list = el("ol", { class: "nb-topics" });
    this.main = el("div", { class: "nb-feed" }, el("p", { class: "text-muted nb-note" }, t("loading")));
    const add = this.canAdd() ? el("button", { type: "button", class: "btn btn-primary btn-small", onclick: () => this.add() }, icon("plus"), t("nb_add")) : null;
    const bar = el("div", { class: "nb-bar" }, el("button", { type: "button", class: "btn btn-ghost btn-small", onclick: back }, icon("chevron-left"), t("nb_parts")), el("h2", { class: "nb-bar-title" }, name), add);
    this.node = el("div", { class: "nb-open" }, bar, el("div", { class: "nb-grid" }, el("nav", { class: "nb-side", "aria-label": name }, this.list), this.main));
    const { store } = app;
    this.off = [store.on("record", (r, info) => r.collection_id === collId && this.changed(r, info)), store.on("record-gone", (r) => this.gone(r.id))];
    this.leaving = (e) => {
      if (!this.busy) return;
      this.flush();
      e.preventDefault();
    };
    addEventListener("beforeunload", this.leaving);
    this.spy = new IntersectionObserver((seen) => this.seen(seen), { root: this.main, rootMargin: "0px 0px -60% 0px" });
    this.load();
  }

  get store() {
    return this.app.store;
  }

  canAdd() {
    return this.store.canCollection("records.create", this.collId) && !this.store.archived;
  }

  inPart(r) {
    const v = r[this.s.by.source]?.[this.s.by.id] ?? null;
    return this.part === NONE ? v === null : v === this.part;
  }

  async load() {
    const { s } = this;
    const where = this.part === NONE ? [`f.${s.by.id}`, "empty"] : [`f.${s.by.id}`, `eq:${this.part}`];
    try {
      const written = [`f.${s.text.id}`, "notempty"];
      this.rows = (await listAll(this.store, this.collId, [...filterParams(s.filters), where, written, ["sort", s.sort]])).filter((r) => !r.deleted_at);
      this.draw();
    } catch (e) {
      fill(this.main, el("p", { class: "message message-error nb-note" }, errorText(e)));
    }
  }

  draw() {
    this.spy.disconnect();
    this.entries.clear();
    fill(this.list, this.rows.map((r) => this.topic(r)));
    fill(this.main, this.rows.length ? this.rows.map((r) => this.entry(r)) : el("p", { class: "text-muted nb-note" }, t("nb_part_empty")));
    requestAnimationFrame(() => this.entries.forEach((x) => x.size?.()));
  }

  text(r) {
    return r[this.s.text.source]?.[this.s.text.id] ?? "";
  }

  /** «OM-01 · Порядок действий»: the record's required texts, else its usual name. */
  name(r) {
    const parts = this.s.fields.filter((f) => f.type === "core.text" && f.required).map((f) => r[f.source]?.[f.id]).filter(Boolean);
    return parts.length ? parts.join(" · ") : recordName(this.store, r).text;
  }

  topic(r) {
    const name = this.name(r);
    return el("li", {}, el("a", { class: `nb-topic${this.text(r) ? "" : " is-empty"}`, href: `#nb-${r.id}`, dataset: { id: r.id }, onclick: (e) => (e.preventDefault(), this.scrollTo(r.id)) }, name));
  }

  writable(r) {
    const { store } = this;
    return !r.deleted_at && store.canCollection("records.update", this.collId) && !store.archived && !store.lockedByOther("record", r.id) && Boolean(this.s.text.write) && store.stateLets(this.collId, r, this.s.text);
  }

  entry(r) {
    const name = this.name(r);
    // Every date the record has, named: «Дата урока 29 декабря».
    const days = this.s.dates.filter((f) => r[f.source]?.[f.id]).map((f) => `${title(f.title)} ${dayText(r[f.source][f.id], this.app.ctx.lang)}`);
    const path = recordPath(this.store, this.collId, r.id);
    const head = el(
      "header",
      { class: "nb-entry-head" },
      el("h3", { class: "nb-entry-title" }, name),
      days.length ? el("span", { class: "text-muted nb-entry-day" }, days.join(" · ")) : null,
      path ? el("a", { class: "nb-entry-link", href: path, title: t("nb_record_page") }, icon("external"), t("nb_record_page")) : null,
    );
    const node = el("article", { class: "nb-entry", id: `nb-${r.id}`, dataset: { id: r.id } }, head);
    const x = { r, node, book: null, size: null };
    if (this.text(r) || !this.writable(r)) this.openBook(x);
    else node.append(el("button", { type: "button", class: "btn btn-link nb-write", onclick: () => this.openBook(x, true) }, t("nb_write")));
    this.entries.set(r.id, x);
    this.spy.observe(node);
    return node;
  }

  /** The record's text as a notebook that grows with it. */
  openBook(x, focus = false) {
    x.node.querySelector(".nb-write")?.remove();
    const book = new Notebook(this.app, x.r, this.s.text, this.writable(x.r));
    const area = book.area;
    x.book = book;
    x.size = () => {
      area.style.height = "auto";
      area.style.height = `${area.scrollHeight + 2}px`;
    };
    area.addEventListener("input", () => {
      x.size();
      this.mark(x.r.id, area.value.trim() !== "");
    });
    x.node.append(book.node);
    if (x.node.isConnected) x.size();
    if (focus) area.focus();
  }

  mark(id, written) {
    this.list.querySelector(`[data-id="${id}"]`)?.classList.toggle("is-empty", !written);
  }

  scrollTo(id) {
    const x = this.entries.get(id);
    if (!x) return;
    x.node.scrollIntoView({ block: "start" });
    this.current(id);
  }

  seen(list) {
    const top = list.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)[0];
    if (top) this.current(top.target.dataset.id);
  }

  current(id) {
    for (const a of this.list.querySelectorAll(".nb-topic")) {
      const on = a.dataset.id === id;
      a.classList.toggle("is-current", on);
      if (on) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
    this.list.querySelector(".is-current")?.scrollIntoView({ block: "nearest" });
  }

  /**
   * A new record of this part, in the panel's usual form: it starts with the part and
   * with every choice all records of the part share (the exam of a part of a course).
   */
  add() {
    this.waitNew = true;
    const start = {};
    for (const f of this.s.fields.filter((x) => x.type === "core.choice" && x.id !== this.s.by.id)) {
      const values = new Set(this.rows.map((r) => r[f.source]?.[f.id] ?? null));
      const [only] = values;
      if (values.size === 1 && only !== null) start[f.id] = only;
    }
    if (this.part !== NONE) start[this.s.by.id] = this.part;
    this.onNew(Object.keys(start).length ? start : null);
  }

  /** A record saved here, in the panel or by someone else. */
  changed(r) {
    const x = this.entries.get(r.id);
    if (r.deleted_at || !this.inPart(r)) return x ? this.gone(r.id) : undefined;
    if (!x) return this.arrived(r);
    if (r.revision < x.r.revision) return;
    const renamed = this.name(r) !== this.name(x.r);
    x.r = r;
    if (x.book) x.book.changed(r);
    else if (this.text(r)) this.openBook(x);
    this.mark(r.id, Boolean(this.text(r)));
    if (renamed && !this.busy) this.place(r);
  }

  /** A record new to this part: put in its place once it has a text; one made from «+» at once, to be written. */
  arrived(r) {
    if (!this.waitNew && !this.text(r)) return;
    this.place(r);
    if (!this.waitNew) return;
    this.waitNew = false;
    const x = this.entries.get(r.id);
    if (!x) return;
    // Its text is written here, so the form steps aside once it has taken the record.
    const { panel } = this.app;
    setTimeout(() => panel.record?.id === r.id && !panel.dirty && panel.close({ ask: false }), 0);
    this.scrollTo(r.id);
    if (!x.book && this.writable(r)) this.openBook(x, true);
  }

  /** The record in its place by the feed's order, its notebooks kept. */
  place(r) {
    const field = this.s.sort.replace(/^-/, "");
    const desc = this.s.sort.startsWith("-");
    const key = (row) => String(row[field] ?? row.fields?.[field] ?? row.extra?.[field] ?? "");
    const rows = this.rows.filter((x) => x.id !== r.id);
    let at = rows.findIndex((x) => collator.compare(key(x), key(r)) * (desc ? -1 : 1) > 0);
    if (at < 0) at = rows.length;
    rows.splice(at, 0, r);
    this.rows = rows;
    const old = this.entries.get(r.id);
    const node = old?.node ?? this.entry(r);
    if (old) old.r = r;
    const next = rows[at + 1] && this.entries.get(rows[at + 1].id)?.node;
    if (!this.main.querySelector(".nb-entry")) fill(this.main);
    this.main.insertBefore(node, next ?? null);
    fill(this.list, this.rows.map((x) => this.topic(x)));
    requestAnimationFrame(() => this.entries.get(r.id)?.size?.());
  }

  gone(id) {
    const x = this.entries.get(id);
    if (!x) return;
    this.spy.unobserve(x.node);
    x.node.remove();
    this.entries.delete(id);
    this.rows = this.rows.filter((r) => r.id !== id);
    this.list.querySelector(`[data-id="${id}"]`)?.parentElement.remove();
  }

  get busy() {
    return [...this.entries.values()].some((x) => x.book?.busy);
  }

  flush() {
    for (const x of this.entries.values()) x.book?.flush();
  }

  destroy() {
    this.flush();
    this.spy.disconnect();
    this.off.forEach((f) => f());
    removeEventListener("beforeunload", this.leaving);
  }
}

/** «29 декабря» from `2026-12-29`. */
function dayText(day, lang) {
  const d = new Date(`${day}T00:00:00Z`);
  return Number.isNaN(d.getTime()) ? day : new Intl.DateTimeFormat(lang, { day: "numeric", month: "long", timeZone: "UTC" }).format(d);
}
