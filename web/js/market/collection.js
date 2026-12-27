// The collection (docs/072): builds an account keeps to install, each with «Install» and
// «Remove». A build hidden or deleted later says so.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import * as api from "./api.js";
import { facts } from "./card.js";
import { thumbnail } from "./thumb.js";
import { installDialog } from "./install.js";

export async function showCollection(root) {
  const [list, directions] = await Promise.all([api.collection(), api.categories()]);
  if (!list.length) {
    fill(root, el("section", { class: "panel mk-empty" }, el("p", {}, t("mk_collection_empty")), el("a", { class: "btn btn-primary", href: "/market" }, t("mk_to_market"))));
    return;
  }
  const remove = async (b) => {
    try {
      await api.uncollect(b.id);
      toast(t("mk_uncollected"), { kind: "success" });
      showCollection(root);
    } catch (e) {
      toast(errorText(e), { kind: "error" });
    }
  };
  const row = (b) =>
    el(
      "li",
      { class: "panel mk-row-item" },
      thumbnail(b),
      el(
        "div",
        { class: "mk-row-body" },
        el("a", { class: "mk-card-title", href: `/market/b/${b.id}` }, title(b.title)),
        el("p", { class: "text-muted" }, facts(b, directions)),
        b.status !== "published" ? el("span", { class: "badge" }, t(`mk_status_${b.status}`)) : null,
      ),
      el(
        "div",
        { class: "mk-row-actions" },
        b.version && b.status === "published" ? el("button", { type: "button", class: "btn btn-primary", onclick: () => installDialog(b) }, t("mk_install")) : null,
        el("button", { type: "button", class: "btn", onclick: () => remove(b) }, t("mk_uncollect")),
      ),
    );
  fill(root, el("p", { class: "text-muted" }, t("mk_collection_intro")), el("ul", { class: "mk-rows" }, list.map(row)));
}
