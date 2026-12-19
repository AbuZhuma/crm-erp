// The scheme of a process (docs/021): its states as boxes, its steps as arrows, the
// record's state marked. Opened from the record panel and from the builder.

import { el } from "../core/dom.js";
import { t, title } from "../core/i18n.js";
import { stateTitles } from "../core/processes.js";
import { openDialog } from "../ui/dialog.js";
import { Graph } from "../ui/graph.js";

/** "30d" as people say it: "30 дн." */
export function afterText(after) {
  const m = /^(\d+)([mhd])$/.exec(after ?? "");
  return m ? t(`after_${m[2]}`, { n: m[1] }) : after;
}

/** Boxes and arrows of a process; `current`: the state to mark, if any. */
export function processGraph(p, field, current = null) {
  const nodes = stateTitles(p, field).map((s) => ({ id: s.id, label: s.title, final: Boolean(s.final), initial: s.id === p.initial, current: s.id === current }));
  const edges = p.transitions.flatMap((s) => s.from.map((from) => ({ from, to: s.to, label: s.after ? `${title(s.title)} · ${afterText(s.after)}` : title(s.title), kind: s.after ? "timed" : null })));
  return { nodes, edges };
}

export function openProcessScheme(p, field, current = null) {
  const graph = new Graph({ ...processGraph(p, field, current), label: title(p.title), className: "graph-tall" });
  const legend = current ? el("p", { class: "text-muted" }, t("graph_current_hint")) : null;
  return openDialog({ title: title(p.title), body: el("div", { class: "process-scheme" }, graph.node, legend), actions: [{ label: t("close"), primary: true }], wide: true, onOpen: () => graph.fit() });
}
