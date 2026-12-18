// Building DOM without HTML strings: text always goes in as text, never parsed as markup.

/**
 * el("button", { class: "btn", onclick: fn, dataset: { id } }, "Save")
 * Keys starting with "on" become listeners; `dataset` and `aria` are objects;
 * `true` sets a boolean attribute, `false`/`null`/`undefined` leaves it out.
 */
export function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") node.className = v;
    else if (k === "dataset") Object.assign(node.dataset, v);
    else if (k === "aria") for (const [a, av] of Object.entries(v)) node.setAttribute(`aria-${a}`, av);
    else if (k.startsWith("on") && typeof v === "function") node.addEventListener(k.slice(2), v);
    else if (k === "value" || k === "checked") node[k] = v;
    else node.setAttribute(k, v === true ? "" : v);
  }
  append(node, children);
  return node;
}

export function append(node, children) {
  for (const c of children.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    node.append(c instanceof Node ? c : String(c));
  }
  return node;
}

export function clear(node) {
  node.replaceChildren();
  return node;
}

/** Replace the children of `node` with `children`. */
export function fill(node, ...children) {
  node.replaceChildren();
  return append(node, children);
}

export const $ = (sel, root = document) => root.querySelector(sel);

/** A unique ID for linking labels, errors and popups. */
let counter = 0;
export const uid = (prefix = "x") => `${prefix}-${++counter}`;

/** Call `fn` at most once per animation frame with the latest arguments. */
export function rafThrottle(fn) {
  let queued = false;
  let args = [];
  return (...a) => {
    args = a;
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => {
      queued = false;
      fn(...args);
    });
  };
}

/** Call `fn` after `ms` of quiet. */
export function debounce(fn, ms) {
  let timer = 0;
  return (...a) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...a), ms);
  };
}
