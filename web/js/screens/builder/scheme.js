// The scheme of a section in the builder (docs/021): its tables, the processes leading
// them, the rules turned on in it and the tables of other sections they are tied to.
// Lines: a reference field, a process on a table, a rule listening to a table, a rule
// writing to one. Choosing a box chooses it in the properties.

import { t, title } from "../../core/i18n.js";
import { processDef } from "../../core/processes.js";
import { Graph } from "../../ui/graph.js";

const REF = "core.ref";

/** Fields of a collection with their source: the schema's, then the user's own. */
function allFields(store, c) {
  return [...(store.schemaOf(c)?.fields ?? []), ...c.fields];
}

/** The table a rule's action works on, as the rule's bound targets give it. */
function actionTable(store, def, row, record) {
  const triggerTable = row.targets[def.trigger.on?.target];
  if (record === "trigger") return triggerTable;
  const source = store.collections.get(triggerTable);
  const field = source && allFields(store, source).find((f) => f.id === record?.field);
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

/** Boxes and lines of the section `b.id`. Box ids: `c:<table>`, `p:<process>`, `r:<rule>`. */
export function sectionGraph(b) {
  const { store } = b;
  const nodes = new Map();
  const edges = [];
  const own = store.collectionsIn(b.id);
  const table = (id) => {
    const key = `c:${id}`;
    if (nodes.has(key)) return key;
    const c = store.collections.get(id);
    if (!c) return null;
    const here = c.section_id === b.id;
    const sub = here ? title(store.schemaOf(c)?.title) : store.sections.get(c.section_id)?.name ?? t("section_hidden");
    nodes.set(key, { id: key, label: c.name, sub, kind: "table", muted: !here });
    return key;
  };
  for (const c of own) table(c.id);
  for (const c of own) {
    for (const f of allFields(store, c)) {
      if (f.type !== REF || !f.target) continue;
      const fit = [...store.collections.values()].filter((x) => store.fits(x.schema, f.target));
      const near = fit.filter((x) => x.section_id === b.id);
      for (const x of near.length ? near : fit) edges.push({ from: table(c.id), to: table(x.id), label: title(f.title), kind: "ref" });
    }
    for (const a of c.processes ?? []) {
      const p = processDef(a.process);
      const key = `p:${a.process}`;
      if (!nodes.has(key)) nodes.set(key, { id: key, label: p ? title(p.title) : a.process, sub: t("graph_kind_process"), kind: "process" });
      edges.push({ from: key, to: table(c.id), kind: "process" });
    }
  }
  for (const row of store.rulesIn(b.id)) {
    const def = store.ruleDefs.get(row.rule);
    if (!def) continue;
    const key = `r:${row.id}`;
    nodes.set(key, { id: key, label: title(def.title), sub: t(row.enabled ? "graph_kind_rule" : `rule_${row.stopped ? "stopped" : "off"}`), kind: "rule" });
    const on = def.trigger.on;
    const watched = on && table(row.targets[on.target]);
    if (watched) edges.push({ from: watched, to: key, label: t(`graph_on_${on.event.split(".")[1]}`), kind: "rule" });
    for (const a of def.do) {
      const target = a.kind === "create" ? row.targets[a.target] : actionTable(store, def, row, a.record);
      const to = target && table(target);
      if (to) edges.push({ from: key, to, label: actionLabel(a), kind: "rule" });
    }
  }
  return { nodes: [...nodes.values()], edges: edges.filter((e) => e.from && e.to) };
}

/** The box of what is chosen in the builder. */
function chosenBox(b) {
  const s = b.sel;
  if (s?.kind === "collection") return `c:${s.id}`;
  if (s?.kind === "rule") return `r:${s.id}`;
  if (s?.kind === "form") return `c:${b.store.forms.get(s.id)?.collection_id}`;
  return null;
}

function choose(b, key) {
  const [kind, id] = [key.slice(0, 1), key.slice(2)];
  if (kind === "c") b.select({ kind: "collection", id });
  else if (kind === "r") b.select({ kind: "rule", id });
  else {
    // A process is set up on its table.
    const c = b.store.collectionsIn(b.id).find((x) => (x.processes ?? []).some((a) => a.process === id));
    if (c) b.select({ kind: "collection", id: c.id });
  }
}

/**
 * The scheme's node, kept between redraws while the section stays the same: choosing a
 * box redraws the builder, and the person's zoom and place should stay.
 */
export function drawScheme(b) {
  const data = sectionGraph(b);
  const key = JSON.stringify(data);
  if (b.scheme?.key !== key) {
    const graph = new Graph({ ...data, label: t("graph_section"), className: "graph-fill", onSelect: (id) => choose(b, id), selected: chosenBox(b) });
    b.scheme = { key, graph };
  } else b.scheme.graph.select(chosenBox(b));
  return b.scheme.graph.node;
}
