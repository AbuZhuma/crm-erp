// Someone changed a record while this person's change waited (a save with an old
// revision, or a change made without a connection): both versions side by side, field
// by field, and the person chooses which value stays (docs/019).

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { formatValue } from "../fields/index.js";
import { openDialog } from "../ui/dialog.js";

const same = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);

/** The fields where `change` differs from the record as it is now: `[{ field, mine, theirs }]`. */
export function differences(fields, change, fresh) {
  const out = [];
  for (const source of ["fields", "extra"]) {
    for (const [id, mine] of Object.entries(change[source] ?? {})) {
      const theirs = fresh[source]?.[id] ?? null;
      if (same(mine, theirs)) continue;
      const field = fields.find((f) => f.id === id && f.source === source) ?? { id, source, type: "core.text", title: id };
      out.push({ field, mine, theirs });
    }
  }
  return out;
}

/** What to put on top of the record now: the values the person kept as theirs. */
export function picked(rows, keepMine) {
  const change = { fields: {}, extra: {} };
  rows.forEach((r, i) => keepMine[i] && (change[r.field.source][r.field.id] = r.mine));
  return Object.keys(change.fields).length || Object.keys(change.extra).length ? change : null;
}

/**
 * Ask. Resolves to the change to save on top of `fresh`, "theirs" (keep the record as it
 * is now), or null when the person closed the window without deciding.
 */
export function askConflict(app, collId, change, fresh) {
  const { ctx, store } = app;
  const rows = differences(store.fieldsOf(collId), change, fresh);
  if (!rows.length) return Promise.resolve("theirs");
  const keepMine = rows.map(() => true);
  const shown = (field, v) => formatValue(field, v, ctx) || "—";
  const who = store.memberName(fresh.updated_by);
  const table = el(
    "table",
    { class: "conflict-table" },
    el("thead", {}, el("tr", {}, el("th", {}, t("conflict_field")), el("th", {}, t("conflict_yours")), el("th", {}, t("conflict_now", { name: who })))),
    el(
      "tbody",
      {},
      rows.map((r, i) => {
        const choice = (mine) =>
          el("label", { class: "conflict-choice" }, el("input", { type: "radio", name: `conflict-${i}`, checked: mine, onchange: () => (keepMine[i] = mine) }), el("span", {}, shown(r.field, mine ? r.mine : r.theirs)));
        return el("tr", {}, el("th", { scope: "row" }, title(r.field.title)), el("td", {}, choice(true)), el("td", {}, choice(false)));
      }),
    ),
  );
  return openDialog({
    title: t("conflict_title"),
    wide: true,
    body: el("div", { class: "form" }, el("p", {}, t("conflict_text_fields")), table),
    actions: [
      { label: t("conflict_theirs"), run: () => "theirs" },
      { label: t("conflict_save_picked"), primary: true, run: () => picked(rows, keepMine) ?? "theirs" },
    ],
  });
}
