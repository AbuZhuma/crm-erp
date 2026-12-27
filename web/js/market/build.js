// A build's page (docs/072): its description and a large thumbnail, what it holds, the
// collection and install buttons, and the author's panel.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import * as api from "./api.js";
import { facts } from "./card.js";
import { thumbnail } from "./thumb.js";
import { rich } from "./text.js";
import { contents } from "./tree.js";
import { installDialog } from "./install.js";
import { authorPanel } from "./edit.js";

export async function showBuild(root, id) {
  const draw = async () => {
    let b;
    let directions;
    try {
      [b, directions] = await Promise.all([api.build(id), api.categories()]);
    } catch (e) {
      fill(root, el("p", { class: "message message-error" }, errorText(e)));
      return;
    }
    document.title = `${title(b.title)} · ${document.title.split(" · ").at(-1)}`;
    const toggle = async () => {
      try {
        await (b.collected ? api.uncollect(b.id) : api.collect(b.id));
        toast(t(b.collected ? "mk_uncollected" : "mk_collected"), { kind: "success" });
        draw();
      } catch (e) {
        toast(errorText(e), { kind: "error" });
      }
    };
    const head = el(
      "div",
      { class: "mk-build-head" },
      el("div", {}, el("h2", { class: "mk-build-title" }, title(b.title)), el("p", { class: "text-muted" }, facts(b, directions))),
      el(
        "div",
        { class: "mk-build-actions" },
        el("button", { type: "button", class: "btn", onclick: toggle }, b.collected ? t("mk_uncollect") : t("mk_collect")),
        b.version ? el("button", { type: "button", class: "btn btn-primary", onclick: () => installDialog(b) }, t("mk_install")) : null,
      ),
    );
    const text = title(b.description).trim();
    fill(
      root,
      el("p", { class: "mk-crumbs" }, el("a", { href: "/market" }, t("mk_back"))),
      el(
        "div",
        { class: "mk-build" },
        el(
          "div",
          { class: "mk-build-main" },
          el("section", { class: "panel" }, head, thumbnail(b, { large: true }), text ? rich(text) : el("p", { class: "text-muted" }, t("mk_no_description"))),
          el("section", { class: "panel" }, el("h2", { class: "panel-title" }, t("mk_contents")), contents(b)),
        ),
        el("div", { class: "mk-build-side" }, b.editable ? authorPanel(b, directions, draw) : null, el("section", { class: "panel" }, el("p", { class: "text-muted" }, t("mk_install_note")))),
      ),
    );
  };
  await draw();
}
