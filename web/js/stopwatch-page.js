// Pages outside a workspace: the running stopwatch ticks in the top bar; it is stopped
// in its workspace, where the face leads.

import { tick } from "./core/clock.js";

const node = document.getElementById("stopwatch");
const face = node?.querySelector(".stopwatch-time");
if (face && !node.dataset.paused) {
  const skew = Number(node.dataset.now) - Date.now();
  tick(face, Number(node.dataset.started), skew, () => node.classList.add("is-long"));
}
