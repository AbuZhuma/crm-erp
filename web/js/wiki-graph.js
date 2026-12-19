// The scheme on a process's wiki page (docs/021): the page carries the process as JSON,
// this draws it with the same component the workspace uses.

import { load } from "./core/i18n.js";
import { processGraph } from "./screens/process-scheme.js";
import { Graph } from "./ui/graph.js";

const box = document.getElementById("wiki-graph");
if (box) {
  const { process, field } = JSON.parse(box.dataset.graph);
  await load(box.dataset.version, document.documentElement.lang);
  const graph = new Graph({ ...processGraph(process, field), label: box.dataset.label });
  box.replaceChildren(graph.node);
}
