// The address and the name of a record's page (docs/081), and the panel's way to it.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { icon } from "../ui/icon.js";

/** `/w/{ws}/s/{section}/r/{id}`, or null when the table is in no section. */
export function recordPath(store, collId, id) {
  const section = store.collections.get(collId)?.section_id;
  return section ? `/w/${store.ws.id}/s/${section}/r/${id}` : null;
}

/**
 * What a record is called: its title field, and the field playing «title» when that is
 * another one («OM-01 · Порядок действий»). `fields`: the IDs used, not shown again.
 */
export function recordName(store, r) {
  const collId = r.collection_id;
  const first = store.titleField(collId);
  const second = store.fieldFor(collId, "title");
  const parts = [first, second?.id !== first?.id ? second : null].filter(Boolean);
  const values = parts.map((f) => r.fields?.[f.id] ?? r.extra?.[f.id]).filter((v) => v !== null && v !== undefined && v !== "");
  return { text: values.join(" · ") || r.id.slice(0, 8), fields: parts.map((f) => f.id) };
}

/** The panel's record on its own page, unless that page is where the panel is. */
export function pageButton(panel) {
  const r = panel.record;
  const href = r && !r.deleted_at && recordPath(panel.app.store, panel.collId, r.id);
  if (!href || location.pathname === href) return null;
  const go = async () => {
    if (panel.dirty && !(await panel.close())) return;
    panel.app.router.go(href);
  };
  return el("button", { type: "button", class: "btn btn-ghost btn-icon", title: t("record_open_page"), "aria-label": t("record_open_page"), onclick: go }, icon("page"));
}
