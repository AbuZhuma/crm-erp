// Icons from the one sprite file (web/icons.svg, docs/025), cached like every static file.
// They are decoration next to a label, so screen readers skip them; a button with only an
// icon carries its name in aria-label.

const SPRITE = new URL("../../icons.svg", import.meta.url).pathname;
const NS = "http://www.w3.org/2000/svg";

/** An inline icon: `icon("plus")`, or with a class of its own: `icon("grip", "drag-grip")`. */
export function icon(name, className = "") {
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("class", className ? `icon ${className}` : "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  const use = document.createElementNS(NS, "use");
  use.setAttribute("href", `${SPRITE}#i-${name}`);
  svg.append(use);
  return svg;
}
