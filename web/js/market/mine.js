// A publisher's builds (docs/072): drafts, published and hidden ones; an administrator
// may list everyone's.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import * as api from "./api.js";
import { grid } from "./card.js";

export async function showMine(root) {
  const rights = await api.myRights();
  if (!rights.publisher) {
    fill(root, el("section", { class: "panel" }, el("p", {}, t("mk_not_publisher"))));
    return;
  }
  const all = new URLSearchParams(location.search).get("all") === "true" && rights.admin;
  const [list, directions] = await Promise.all([api.mine(all), api.categories()]);
  fill(
    root,
    el("p", { class: "mk-crumbs" }, el("a", { href: "/market" }, t("mk_back"))),
    el(
      "div",
      { class: "mk-bar" },
      el("p", { class: "text-muted mk-grow" }, t("mk_mine_intro")),
      rights.admin ? el("a", { class: "btn", href: all ? "/market/mine" : "/market/mine?all=true" }, all ? t("mk_mine_only") : t("mk_mine_all")) : null,
    ),
    grid(list, directions, t("mk_mine_none")),
  );
}
