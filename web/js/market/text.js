// A description in a little markdown: paragraphs, `- ` lists and `#` headings. Text goes
// in as text, never as markup.

import { el } from "../core/dom.js";

const ITEM = /^\s*-\s+/;

/** Lines of one paragraph: runs of `- ` items become lists, other runs paragraphs. */
function block(box, lines) {
  let run = [];
  let items = false;
  const flush = () => {
    if (run.length) box.append(items ? el("ul", {}, run.map((l) => el("li", {}, l.replace(ITEM, "")))) : el("p", {}, run.join(" ")));
    run = [];
  };
  for (const line of lines) {
    if (ITEM.test(line) !== items) flush();
    items = ITEM.test(line);
    run.push(line);
  }
  flush();
}

export function rich(source) {
  const box = el("div", { class: "mk-text" });
  for (const part of String(source ?? "").split(/\n\s*\n/)) {
    const lines = part.split("\n").filter((l) => l.trim());
    if (!lines.length) continue;
    if (/^#{1,3}\s/.test(lines[0])) {
      box.append(el("h3", {}, lines[0].replace(/^#+\s*/, "")));
      block(box, lines.slice(1));
    } else {
      block(box, lines);
    }
  }
  return box;
}
