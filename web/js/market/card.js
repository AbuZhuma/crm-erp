// A build's card: thumbnail, title, the first line of its description and what it is.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { thumbnail } from "./thumb.js";

export const kindName = (kind) => t(`mk_kind_${kind}`);

/** The first paragraph of a description, without markdown marks. */
export function brief(description) {
  const text = title(description).split(/\n\s*\n/)[0] ?? "";
  return text.replace(/[#*_`>]/g, "").replace(/^\s*-\s+/gm, "").trim();
}

export function author(b) {
  return b.author_user_id ? b.author_name || b.author_user_id : t("mk_system");
}

/** Facts under the title: direction, kind, author, installs. */
export function facts(b, directions) {
  const dir = directions.find((d) => d.id === b.category_id);
  return [dir ? title(dir.title) : null, kindName(b.kind), author(b), t("mk_installs", { n: b.installs ?? 0 })].filter(Boolean).join(" · ");
}

export function card(b, directions) {
  return el(
    "a",
    { class: "panel mk-card", href: `/market/b/${b.id}` },
    thumbnail(b),
    el(
      "div",
      { class: "mk-card-body" },
      el("div", { class: "mk-card-head" }, el("h3", { class: "mk-card-title" }, title(b.title)), b.collected ? el("span", { class: "badge badge-ok" }, t("mk_in_collection")) : null),
      el("p", { class: "mk-card-brief" }, brief(b.description)),
      el("p", { class: "mk-card-facts text-muted" }, facts(b, directions)),
      b.status !== "published" ? el("span", { class: "badge" }, t(`mk_status_${b.status}`)) : null,
    ),
  );
}

export function grid(list, directions, emptyText) {
  if (!list.length) return el("p", { class: "text-muted mk-none" }, emptyText);
  return el("div", { class: "mk-grid" }, list.map((b) => card(b, directions)));
}
