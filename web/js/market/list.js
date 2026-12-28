// The marketplace (docs/072): directions on the left, search and the kind on top, the
// published builds as cards. The choice stays in the address, so it can be shared.

import { el, fill, debounce } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import * as api from "./api.js";
import { grid } from "./card.js";

const KINDS = ["space", "section", "blocks", "data"];

function state() {
  const q = new URLSearchParams(location.search);
  return { category: q.get("category") ?? "", kind: q.get("kind") ?? "", q: q.get("q") ?? "" };
}

function remember(s) {
  const q = new URLSearchParams(Object.entries(s).filter(([, v]) => v));
  history.replaceState(null, "", q.toString() ? `?${q}` : location.pathname);
}

export async function showList(root) {
  const [directions, rights] = await Promise.all([api.categories(), api.myRights()]);
  const s = state();
  const results = el("div", { class: "mk-results" });
  const nav = el("nav", { class: "panel mk-nav", "aria-label": t("mk_directions") });
  const load = async () => {
    remember(s);
    const params = Object.entries(s).filter(([, v]) => v);
    try {
      fill(results, grid(await api.builds(params), directions, t("mk_none")));
    } catch (e) {
      fill(results, el("p", { class: "message message-error" }, errorText(e)));
    }
    for (const a of nav.querySelectorAll("a")) a.classList.toggle("is-active", a.dataset.id === s.category);
  };
  const link = (id, text) =>
    el("a", { href: id ? `?category=${id}` : "?", dataset: { id }, onclick: (e) => { e.preventDefault(); s.category = id; load(); } }, text);
  nav.append(el("h2", { class: "mk-nav-title" }, t("mk_directions")), link("", t("mk_all")), ...directions.map((d) => link(d.id, title(d.title))));

  const search = el("input", { class: "input mk-search", type: "search", value: s.q, placeholder: t("mk_search"), "aria-label": t("mk_search") });
  search.addEventListener("input", debounce(() => { s.q = search.value.trim(); load(); }, 250));
  const kinds = el(
    "div",
    { class: "mk-kinds", role: "group", "aria-label": t("mk_kind") },
    ["", ...KINDS].map((k) =>
      el("button", {
        type: "button",
        class: `btn btn-small${s.kind === k ? " btn-primary" : ""}`,
        dataset: { kind: k },
        onclick: (e) => {
          s.kind = k;
          for (const b of kinds.children) b.classList.toggle("btn-primary", b === e.currentTarget);
          load();
        },
      }, k ? t(`mk_kind_${k}`) : t("mk_all")),
    ),
  );
  const links = el(
    "div",
    { class: "mk-links" },
    rights.publisher ? el("a", { class: "btn", href: "/market/mine" }, t("mk_mine")) : null,
    rights.admin ? el("a", { class: "btn", href: "/market/admin" }, t("mk_admin")) : null,
  );
  fill(root, el("div", { class: "mk-layout" }, nav, el("div", { class: "mk-main" }, el("div", { class: "mk-bar" }, search, kinds, links), results)));
  await load();
}
