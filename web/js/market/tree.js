// What a build holds, as a tree: sections, their pages and blocks; tables with fields.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";

function blockName(b) {
  if (b.widget) return title(b.title) || t("mk_block_widget");
  const key = `kind_${String(b.kind ?? "").replace(/^core\./, "")}`;
  return t(key) === key ? t("kind_view") : t(key);
}

const list = (items) => el("ul", { class: "mk-tree" }, items);

function tables(p) {
  return (p.tables ?? []).map((x) =>
    el("li", {}, el("strong", {}, x.name), el("span", { class: "text-muted" }, ` — ${(x.fields ?? []).map(title).join(", ")}${x.count > (x.fields ?? []).length ? " …" : ""}`)),
  );
}

export function contents(build) {
  const p = build.preview ?? {};
  const box = el("div", { class: "mk-contents" });
  if (build.kind === "blocks") {
    box.append(el("h3", {}, t("mk_blocks")), list((p.blocks ?? []).map((b) => el("li", {}, blockName(b)))));
    box.append(el("h3", {}, t("mk_needs_tables")), el("p", { class: "text-muted" }, t("mk_needs_tables_text")), list(tables(p)));
    return box;
  }
  const sections = (p.sections ?? []).map((s) =>
    el(
      "li",
      { class: `mk-depth-${Math.min(3, s.depth)}` },
      el("strong", {}, s.name),
      (s.pages ?? []).length
        ? list(s.pages.map((pg) => el("li", {}, pg.name, el("span", { class: "text-muted" }, pg.blocks.length ? ` — ${pg.blocks.map(blockName).join(", ")}` : ""))))
        : null,
    ),
  );
  box.append(el("h3", {}, t("mk_sections")), list(sections));
  if ((p.tables ?? []).length) box.append(el("h3", {}, t("mk_tables")), list(tables(p)));
  const c = p.counts ?? {};
  box.append(el("p", { class: "text-muted" }, t("mk_counts", { sections: c.sections ?? 0, tables: c.tables ?? 0, pages: c.pages ?? 0, rules: c.rules ?? 0 })));
  return box;
}
