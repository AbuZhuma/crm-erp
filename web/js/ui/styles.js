// Styles of a rare screen or block, linked the first time they are needed: the pages
// most opened do not carry them (docs/025). Resolved once the sheet has come (or failed:
// the screen is shown either way).

import { el } from "../core/dom.js";

const linked = new Map();

/** Link `css/{name}.css` for each name, once; resolves when all have loaded. */
export function styles(...names) {
  return Promise.all(names.map(link));
}

function link(name) {
  if (!linked.has(name)) {
    linked.set(
      name,
      new Promise((done) => {
        const node = el("link", { rel: "stylesheet", href: new URL(`../../css/${name}.css`, import.meta.url).pathname });
        node.addEventListener("load", done);
        node.addEventListener("error", done);
        document.head.append(node);
      }),
    );
  }
  return linked.get(name);
}
