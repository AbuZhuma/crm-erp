// Records of the workspace's own tables taken into a data package with a section's
// (docs/079): the exam, its registration, a goal. Only tables that declare an
// interface may give records, since a package finds its table by the interface.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import * as api from "../core/api.js";

/** Records of a table shown to pick from at most. */
const MAX_RECORDS = 50;
const PERIOD = "core.period";

/** A record's name: its title field, else the first values it has. */
function label(store, c, r) {
  const name = store.titleField(c.id);
  if (name && r.fields[name.id]) return String(r.fields[name.id]);
  const shown = store
    .fieldsOf(c.id)
    .map((f) => r.fields[f.id])
    .filter((v) => v !== null && v !== undefined && v !== "" && typeof v !== "object");
  return shown.length ? shown.slice(0, 3).join(" · ") : r.id;
}

async function recordsOf(store, c) {
  const page = await api.get(store.path(`/collections/${c.id}/records`), [["limit", String(MAX_RECORDS)], ["sort", "-created_at"]]);
  return (page.items ?? []).map((r) => ({ id: r.id, label: label(store, c, r) }));
}

/** Tables whose records may go with a section's; weeks are not, the package adds its own. */
function givers(store, section) {
  return [...store.collections.values()].filter((c) => {
    const ifaces = store.schemaOf(c)?.implements ?? [];
    return c.section_id !== section && ifaces.length && !ifaces.includes(PERIOD);
  });
}

/** Checkboxes of records of the tables outside `section`; `picked()` gives their IDs. */
export async function recordPicker(store, section) {
  const tables = givers(store, section);
  const boxes = [];
  const groups = await Promise.all(
    tables.map(async (c) => {
      const list = await recordsOf(store, c).catch(() => []);
      if (!list.length) return null;
      const rows = list.map((r) => {
        const box = el("input", { type: "checkbox", class: "checkbox", value: r.id });
        boxes.push(box);
        return el("label", { class: "check-row" }, box, el("span", {}, r.label));
      });
      return el("div", { class: "mk-data-pick" }, el("span", { class: "dialog-subtitle" }, c.name), rows);
    }),
  );
  const shown = groups.filter(Boolean);
  const node = el("div", { class: "dialog-stack" }, el("p", { class: "text-muted mk-hint" }, t(shown.length ? "mk_make_records_hint" : "mk_make_records_none")), shown);
  return { node, picked: () => boxes.filter((b) => b.checked).map((b) => b.value) };
}
