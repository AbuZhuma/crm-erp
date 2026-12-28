// Data packages on the marketplace's pages (docs/079): what a package holds with the
// first rows of each table, its form with the preview, and a section's packages.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formWithPreview } from "./data-install.js";
import { installDialog } from "./install.js";

/** Columns of the first rows shown at most. */
const MAX_COLUMNS = 5;

const shown = (v) => (Array.isArray(v) ? v.join(", ") : v === true ? "✓" : v === false ? "" : String(v ?? ""));

function rows(table) {
  const used = table.fields.filter((f) => table.rows.some((r) => r[f.id] !== undefined && r[f.id] !== null && r[f.id] !== "")).slice(0, MAX_COLUMNS);
  if (!used.length) return null;
  return el(
    "table",
    { class: "table mk-data-rows" },
    el("thead", {}, el("tr", {}, used.map((f) => el("th", {}, title(f.title) || f.id)))),
    el("tbody", {}, table.rows.map((r) => el("tr", {}, used.map((f) => el("td", {}, shown(r[f.id])))))),
  );
}

/** What the package holds, table by table. */
export function dataContents(b) {
  const tables = b.data?.tables ?? [];
  return el(
    "div",
    { class: "mk-contents" },
    tables.map((x) => [
      el("h3", {}, x.name, el("span", { class: "text-muted" }, ` · ${t("mk_data_count", { n: x.count })}`)),
      x.interface ? el("p", { class: "text-muted mk-hint" }, t("mk_data_space_table")) : null,
      rows(x),
    ]),
  );
}

/** The form and its preview on the package's page; the install asks where. */
export function dataFormPanel(b) {
  if (!b.data?.plan?.form?.length) return el("p", { class: "text-muted" }, t("mk_data_no_form"));
  const fw = formWithPreview(b, () => ({}));
  fw.refresh();
  return el(
    "div",
    { class: "dialog-stack" },
    el("p", { class: "text-muted mk-hint" }, t("mk_data_form_hint")),
    fw.node,
    b.version ? el("div", {}, el("button", { type: "button", class: "btn btn-primary", onclick: () => installDialog(b) }, t("mk_install"))) : null,
  );
}

/** A section's data packages, each a link to its page. */
export function packagesPanel(b) {
  if (!b.packages?.length) return null;
  return el(
    "section",
    { class: "panel" },
    el("h2", { class: "panel-title" }, t("mk_packages")),
    el("p", { class: "text-muted mk-hint" }, t("mk_packages_hint")),
    el("ul", { class: "mk-tree" }, b.packages.map((p) => el("li", {}, el("a", { href: `/market/b/${p.id}` }, title(p.title))))),
  );
}
