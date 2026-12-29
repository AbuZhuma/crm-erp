// A notebook block (docs/091): first the parts of a table as cards — the options of its
// choice field, with how many texts are written — and, once one is opened, the texts of
// that part one after another to read and change. The open part is in the address
// (`?nb=<block>.<option>`), so «back» and a reload keep it.

import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { styles } from "../../ui/styles.js";
import { icon } from "../../ui/icon.js";
import { filterParams, listAll, notebookSettings, NONE } from "./settings.js";
import { Feed } from "./feed.js";

export class NotebookBlock {
  /** `onOpen(open)`: a part was opened or closed, so the page shows this block alone. */
  constructor(app, block, n, view, { onNew, onOpen }) {
    this.app = app;
    this.block = block;
    this.n = n;
    this.view = view;
    this.collId = block.collection;
    this.onNew = onNew;
    this.onOpen = onOpen;
    this.part = null;
    this.feed = null;
    this.node = el("div", { class: "nb" }, el("p", { class: "text-muted nb-note" }, t("loading")));
    this.ready = styles("notebook-view", "record-page");
  }

  get store() {
    return this.app.store;
  }

  /** The part the address names for this block, if any. */
  update(query) {
    const [n, part] = (query.get("nb") ?? "").split(".");
    const asked = n === String(this.n) && part ? part : null;
    if (asked === this.part && (this.feed || this.cards)) return;
    this.part = asked;
    this.ready.then(() => (asked ? this.openPart(asked) : this.showCards()));
  }

  settings() {
    return notebookSettings(this.store, this.block, this.view);
  }

  async showCards() {
    this.closeFeed();
    this.onOpen(false);
    const s = this.settings();
    if (!s) return fill(this.node, el("p", { class: "message message-info nb-note" }, t("nb_needs")));
    this.cards = true;
    try {
      const base = filterParams(s.filters);
      const [all, written] = await Promise.all([
        listAll(this.store, this.collId, [...base, ["fields", s.by.id]]),
        listAll(this.store, this.collId, [...base, [`f.${s.text.id}`, "notempty"], ["fields", s.by.id]]),
      ]);
      if (this.part) return;
      fill(this.node, this.cardList(s, count(all, s.by), count(written, s.by)));
    } catch (e) {
      fill(this.node, el("p", { class: "message message-error nb-note" }, errorText(e)));
    }
  }

  cardList(s, all, written) {
    const parts = [...s.by.options.map((o) => ({ id: o.id, name: title(o.title) })), { id: NONE, name: t("nb_no_part") }].filter((p) => all.get(p.id));
    if (!parts.length) return el("p", { class: "text-muted nb-note" }, t("nb_empty"));
    return el(
      "ul",
      { class: "nb-cards" },
      parts.map((p) =>
        el(
          "li",
          {},
          el(
            "a",
            { class: "nb-card", href: this.href(p.id), onclick: (e) => (e.preventDefault(), this.go(p.id)) },
            icon("book", "nb-card-icon"),
            el("span", { class: "nb-card-name" }, p.name),
            el("span", { class: "nb-card-count text-muted" }, t("nb_written", { n: written.get(p.id) ?? 0, m: all.get(p.id) })),
          ),
        ),
      ),
    );
  }

  href(part) {
    const q = new URLSearchParams(location.search);
    if (part) q.set("nb", `${this.n}.${part}`);
    else q.delete("nb");
    q.delete("record");
    const s = q.toString();
    return location.pathname + (s ? `?${s}` : "");
  }

  /** Into a part, or back to the cards: a step of the history, so «back» returns. */
  go(part) {
    history.pushState(null, "", this.href(part));
    this.update(new URLSearchParams(location.search));
  }

  async openPart(part) {
    const s = this.settings();
    if (!s) return this.showCards();
    this.cards = false;
    this.closeFeed();
    this.onOpen(true);
    const name = part === NONE ? t("nb_no_part") : title(s.by.options.find((o) => o.id === part)?.title) || part;
    this.feed = new Feed(this.app, this.collId, s, part, { name, back: () => this.go(null), onNew: (start) => this.onNew(start) });
    fill(this.node, this.feed.node);
  }

  closeFeed() {
    this.feed?.destroy();
    this.feed = null;
  }

  /** The form the panel opens this table's records with. */
  get form() {
    return this.block.groups ?? this.block.form ?? null;
  }

  /** Is a text being written still unsaved? */
  get busy() {
    return Boolean(this.feed?.busy);
  }

  destroy() {
    this.closeFeed();
  }
}

/** How many records each option holds. */
function count(records, by) {
  const out = new Map();
  for (const r of records) {
    const v = r[by.source]?.[by.id] ?? NONE;
    out.set(v, (out.get(v) ?? 0) + 1);
  }
  return out;
}
