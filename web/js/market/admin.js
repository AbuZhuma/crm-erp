// The marketplace's administration (docs/072): directions and the accounts that publish.

import { el, fill } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { toast } from "../ui/toast.js";
import * as api from "./api.js";

const run = (fn, again) => async () => {
  try {
    await fn();
    again();
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
};

function directions(list, again) {
  const rows = list.map((d) =>
    el(
      "tr",
      { class: d.archived_at ? "text-muted" : null },
      el("td", {}, title(d.title)),
      el("td", {}, d.title.en),
      el("td", {}, d.slug),
      el("td", { class: "table-actions" }, el("button", { type: "button", class: "btn btn-small", onclick: run(() => api.updateCategory(d.id, { archived: !d.archived_at }), again) }, d.archived_at ? t("restore") : t("mk_archive"))),
    ),
  );
  const ru = el("input", { class: "input", placeholder: t("mk_title_ru"), maxlength: "60" });
  const en = el("input", { class: "input", placeholder: t("mk_title_en"), maxlength: "60" });
  const slug = el("input", { class: "input", placeholder: "slug", maxlength: "40" });
  const add = el(
    "form",
    { class: "mk-admin-form", onsubmit: (e) => { e.preventDefault(); run(() => api.createCategory({ slug: slug.value, title: { ru: ru.value, en: en.value } }), again)(); } },
    ru, en, slug,
    el("button", { type: "submit", class: "btn btn-primary" }, t("mk_direction_add")),
  );
  return el(
    "section",
    { class: "panel" },
    el("h2", { class: "panel-title" }, t("mk_directions")),
    el("table", { class: "table" }, el("thead", {}, el("tr", {}, el("th", {}, "RU"), el("th", {}, "EN"), el("th", {}, "slug"), el("th", {}))), el("tbody", {}, rows)),
    add,
  );
}

function publishers(list, again) {
  const rows = list.map((p) =>
    el(
      "tr",
      {},
      el("td", {}, p.username ?? ""),
      el("td", {}, p.user_id),
      el("td", {}, p.granted_at.slice(0, 10)),
      el("td", { class: "table-actions" }, el("button", { type: "button", class: "btn btn-small btn-danger", onclick: run(() => api.revoke(p.user_id), again) }, t("mk_revoke"))),
    ),
  );
  const id = el("input", { class: "input", placeholder: "AZ-XXXXXXXX", maxlength: "11" });
  const add = el(
    "form",
    { class: "mk-admin-form", onsubmit: (e) => { e.preventDefault(); run(() => api.grant(id.value.trim()), again)(); } },
    id,
    el("button", { type: "submit", class: "btn btn-primary" }, t("mk_grant")),
  );
  return el(
    "section",
    { class: "panel" },
    el("h2", { class: "panel-title" }, t("mk_publishers")),
    el("p", { class: "text-muted" }, t("mk_publishers_text")),
    list.length ? el("table", { class: "table" }, el("tbody", {}, rows)) : el("p", { class: "text-muted" }, t("mk_publishers_none")),
    add,
  );
}

export async function showAdmin(root) {
  const rights = await api.myRights();
  if (!rights.admin) {
    fill(root, el("section", { class: "panel" }, el("p", {}, t("mk_not_admin"))));
    return;
  }
  const again = () => showAdmin(root);
  const [cats, pubs] = await Promise.all([api.categories(), api.publishers()]);
  fill(root, el("p", { class: "mk-crumbs" }, el("a", { href: "/market" }, t("mk_back"))), el("div", { class: "mk-admin" }, directions(cats, again), publishers(pubs, again)));
}
