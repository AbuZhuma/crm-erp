// A choice with search: a button showing the chosen option; the list opens with a search
// box. Options: `{ id, label, hint? }`, or a `load(query)` that returns them (references).
// With `adds`, what is typed and not on the list can be taken as a new value.

import { el, debounce } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { popover } from "./popover.js";
import { icon } from "./icon.js";

export class Select {
  constructor({ options = [], load, value = null, label, empty = t("choose"), allowClear = true, onChange, disabled = false, adds = false }) {
    this.options = options;
    this.adds = adds;
    this.load = load;
    this.value = value;
    this.empty = empty;
    this.allowClear = allowClear;
    this.onChange = onChange;
    this.known = new Map(options.map((o) => [o.id, o]));
    this.node = el("button", {
      type: "button",
      class: "input select",
      "aria-haspopup": "listbox",
      "aria-label": label,
      disabled,
      onclick: () => this.openList(),
      onkeydown: (e) => {
        if (e.key === "ArrowDown" || (e.key.length === 1 && !e.ctrlKey && !e.metaKey)) {
          e.preventDefault();
          this.openList(e.key.length === 1 ? e.key : "");
        }
      },
    });
    this.show();
  }

  /** Teach the select a label for a value it has not loaded (a reference). */
  remember(option) {
    this.known.set(option.id, option);
    this.show();
  }

  set(value) {
    this.value = value;
    this.show();
  }

  show() {
    const o = this.known.get(this.value);
    this.node.replaceChildren(el("span", { class: o ? "" : "select-empty" }, o ? o.label : this.value ?? this.empty), icon("chevron-down", "select-arrow"));
  }

  async openList(typed = "") {
    const search = el("input", { class: "input select-search", type: "search", placeholder: t("search"), value: typed, "aria-label": t("search") });
    const list = el("ul", { class: "select-list", role: "listbox" });
    const box = el("div", { class: "select-box" }, search, list);
    let shown = [];
    let active = 0;
    const pick = (o) => {
      pop.close();
      this.value = o ? o.id : null;
      if (o) this.known.set(o.id, o.added ? { id: o.id, label: o.id } : o);
      this.show();
      this.node.focus();
      this.onChange?.(this.value);
    };
    const draw = () => {
      const rows = shown.map((o, i) =>
        el("li", {
          role: "option",
          class: `select-option${i === active ? " is-active" : ""}${o.id === this.value ? " is-chosen" : ""}`,
          "aria-selected": String(o.id === this.value),
          onpointerdown: (e) => e.preventDefault(),
          onclick: () => pick(o),
        }, o.label, o.hint && el("span", { class: "select-hint" }, o.hint)),
      );
      if (this.allowClear && this.value !== null) {
        rows.unshift(el("li", { role: "option", class: "select-option select-clear", onpointerdown: (e) => e.preventDefault(), onclick: () => pick(null) }, t("clear")));
      }
      if (!shown.length) rows.push(el("li", { class: "select-none" }, t("nothing_found")));
      list.replaceChildren(...rows);
      list.querySelector(".is-active")?.scrollIntoView({ block: "nearest" });
    };
    const filter = async () => {
      const q = search.value.trim().toLowerCase();
      shown = this.load ? await this.load(q) : this.options.filter((o) => `${o.label} ${o.hint ?? ""}`.toLowerCase().includes(q));
      const typed = search.value.trim();
      if (this.adds && typed && !shown.some((o) => o.label.toLowerCase() === q || o.id === typed)) {
        shown = [...shown, { id: typed, label: t("choice_add", { value: typed }), added: true }];
      }
      active = Math.max(0, shown.findIndex((o) => o.id === this.value));
      draw();
    };
    search.addEventListener("input", this.load ? debounce(filter, 200) : filter);
    search.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") active = Math.min(active + 1, shown.length - 1);
      else if (e.key === "ArrowUp") active = Math.max(active - 1, 0);
      else if (e.key === "Enter") return e.preventDefault(), shown[active] && pick(shown[active]);
      else return;
      e.preventDefault();
      draw();
    });
    const pop = popover(this.node, box, { className: "popover-select", width: "anchor" });
    search.focus();
    await filter();
    pop.place();
  }
}
