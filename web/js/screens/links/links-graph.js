// What the links screen shows (docs/085): the section's tables with their fields, the
// tables of other sections their links reach, the rules turned on in the section; and
// the lines — a reference field to the table it points at, a rule from the table it
// listens to, a rule to the table it writes. Data only, no DOM.

import { t, title } from "../../core/i18n.js";
import { processDef } from "../../core/processes.js";

const REF = "core.ref";

/** Fields of a table with where they come from: the ready table's (locked), then the table's own. */
export function fieldsOf(store, c) {
  const schema = store.schemaOf(c);
  if (c.own) return (c.own.fields ?? []).map((f) => ({ ...f, locked: false }));
  return [...(schema?.fields ?? []).map((f) => ({ ...f, locked: true })), ...c.fields.map((f) => ({ ...f, locked: false }))];
}

/** The tables a reference field points at: those of this section first, else any that fit. */
export function refTargets(store, sectionId, f) {
  const fit = [...store.collections.values()].filter((x) => store.fits(x.schema, f.target));
  const near = fit.filter((x) => x.section_id === sectionId);
  return near.length ? near : fit;
}

/** The table a rule's action works on, as the rule's bound targets give it. */
function actionTable(store, def, row, record) {
  const triggerTable = row.targets[def.trigger.on?.target];
  if (record === "trigger") return triggerTable;
  const source = store.collections.get(triggerTable);
  const field = source && fieldsOf(store, source).find((f) => f.id === record?.field);
  if (!field?.target) return null;
  return Object.values(row.targets).find((id) => {
    const c = store.collections.get(id);
    return c && store.fits(c.schema, field.target);
  });
}

function actionLabel(a) {
  if (a.kind === "create") return t("graph_creates");
  if (a.kind === "update") return t("graph_updates");
  const step = processDef(a.process)?.transitions.find((s) => s.id === a.transition);
  return t("graph_step", { step: step ? title(step.title) : a.transition });
}

/**
 * `{ nodes, edges }`. A node: `{ id, kind: "table" | "rule", ... }` — a table `c:<id>` with
 * `c`, `here`, `fields`, `processes`; a rule `r:<id>` with `row`, `name`, `on`. An edge:
 * `{ id, from, to, kind: "ref" | "watch" | "write", label, coll?, field? }`.
 */
export function linksGraph(store, sectionId) {
  const nodes = new Map();
  const edges = [];
  const table = (id) => {
    const key = `c:${id}`;
    if (nodes.has(key)) return key;
    const c = store.collections.get(id);
    if (!c) return null;
    const here = c.section_id === sectionId;
    const processes = (c.processes ?? []).map((a) => title(processDef(a.process)?.title) || a.process);
    nodes.set(key, { id: key, kind: "table", c, here, section: here ? null : (store.sections.get(c.section_id)?.name ?? t("section_hidden")), fields: here ? fieldsOf(store, c) : [], processes: here ? processes : [] });
    return key;
  };
  const own = store.collectionsIn(sectionId);
  for (const c of own) table(c.id);
  for (const c of own) {
    for (const f of fieldsOf(store, c)) {
      if (f.type !== REF || !f.target) continue;
      for (const x of refTargets(store, sectionId, f)) edges.push({ id: `f:${c.id}:${f.id}:${x.id}`, from: table(c.id), to: table(x.id), kind: "ref", label: title(f.title), coll: c.id, field: f.id });
    }
  }
  for (const row of store.rulesIn(sectionId)) {
    const def = store.ruleDefs.get(row.rule);
    if (!def) continue;
    const key = `r:${row.id}`;
    nodes.set(key, { id: key, kind: "rule", row, name: title(def.title), on: row.enabled });
    const on = def.trigger.on;
    const watched = on && table(row.targets[on.target]);
    if (watched) edges.push({ id: `w:${row.id}`, from: watched, to: key, kind: "watch", label: t(`graph_on_${on.event.split(".")[1]}`) });
    def.do.forEach((a, i) => {
      const target = a.kind === "create" ? row.targets[a.target] : actionTable(store, def, row, a.record);
      const to = target && table(target);
      if (to) edges.push({ id: `d:${row.id}:${i}`, from: key, to, kind: "write", label: actionLabel(a) });
    });
  }
  return { nodes: [...nodes.values()], edges: edges.filter((e) => e.from && e.to) };
}
