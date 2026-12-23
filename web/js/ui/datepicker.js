// A date field: type the date, or pick it in a calendar (the button, or Alt+Down).
// In the calendar arrows move by day and week, PageUp/PageDown by month, Enter picks.

import { el } from "../core/dom.js";
import { t, language } from "../core/i18n.js";
import { formatDate, isoDate, parseDate } from "../core/format.js";
import { popover } from "./popover.js";
import { icon } from "./icon.js";

const LOCALES = { ru: "ru-RU", en: "en-US" };

/** Days of a month grid: weeks from Monday (ru) or Sunday (en), with days around. */
export function monthGrid(year, month, mondayFirst) {
  const first = new Date(Date.UTC(year, month - 1, 1));
  const shift = (first.getUTCDay() + (mondayFirst ? 6 : 0)) % 7;
  const start = Date.UTC(year, month - 1, 1 - shift);
  const days = [];
  for (let i = 0; i < 42; i++) {
    const d = new Date(start + i * 86400000);
    days.push({ iso: isoDate(d.getUTCFullYear(), d.getUTCMonth() + 1, d.getUTCDate()), day: d.getUTCDate(), inMonth: d.getUTCMonth() === month - 1 });
  }
  return days;
}

function addDays(iso, n) {
  const [y, m, d] = iso.split("-").map(Number);
  const x = new Date(Date.UTC(y, m - 1, d + n));
  return isoDate(x.getUTCFullYear(), x.getUTCMonth() + 1, x.getUTCDate());
}

function addMonths(iso, n) {
  const [y, m, d] = iso.split("-").map(Number);
  const target = new Date(Date.UTC(y, m - 1 + n, 1));
  const last = new Date(Date.UTC(target.getUTCFullYear(), target.getUTCMonth() + 1, 0)).getUTCDate();
  return isoDate(target.getUTCFullYear(), target.getUTCMonth() + 1, Math.min(d, last));
}

export function todayIso() {
  const n = new Date();
  return isoDate(n.getFullYear(), n.getMonth() + 1, n.getDate());
}

/** Open a calendar under `anchor`; `onPick(iso)` gets the chosen date. */
export function openCalendar(anchor, value, onPick) {
  const lang = language();
  const mondayFirst = lang !== "en";
  let focus = value || todayIso();
  const head = el("div", { class: "cal-head" });
  const grid = el("div", { class: "cal-grid", role: "grid" });
  const box = el("div", { class: "cal" }, head, grid);
  const monthName = new Intl.DateTimeFormat(LOCALES[lang], { month: "long", year: "numeric", timeZone: "UTC" });
  const dayName = new Intl.DateTimeFormat(LOCALES[lang], { weekday: "short", timeZone: "UTC" });

  const draw = () => {
    const [y, m] = focus.split("-").map(Number);
    head.replaceChildren(
      el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("cal_prev"), onclick: () => move(addMonths(focus, -1)) }, icon("chevron-left")),
      el("span", { class: "cal-title" }, monthName.format(new Date(Date.UTC(y, m - 1, 1)))),
      el("button", { type: "button", class: "btn btn-ghost btn-icon", "aria-label": t("cal_next"), onclick: () => move(addMonths(focus, 1)) }, icon("chevron-right")),
    );
    const days = monthGrid(y, m, mondayFirst);
    const names = days.slice(0, 7).map((d) => el("span", { class: "cal-dow" }, dayName.format(new Date(`${d.iso}T00:00:00Z`))));
    const cells = days.map((d) =>
      el("button", {
        type: "button",
        class: `cal-day${d.inMonth ? "" : " is-other"}${d.iso === value ? " is-chosen" : ""}${d.iso === todayIso() ? " is-today" : ""}`,
        tabindex: d.iso === focus ? "0" : "-1",
        "aria-label": formatDate(d.iso, lang),
        "aria-pressed": String(d.iso === value),
        dataset: { iso: d.iso },
        onclick: () => pick(d.iso),
      }, d.day),
    );
    grid.replaceChildren(...names, ...cells);
    grid.querySelector(`[data-iso="${focus}"]`)?.focus();
  };
  const move = (iso) => {
    focus = iso;
    draw();
  };
  const pick = (iso) => {
    pop.close();
    onPick(iso);
  };
  grid.addEventListener("keydown", (e) => {
    const steps = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 };
    if (steps[e.key]) move(addDays(focus, steps[e.key]));
    else if (e.key === "PageUp") move(addMonths(focus, -1));
    else if (e.key === "PageDown") move(addMonths(focus, 1));
    else if (e.key === "Home") move(todayIso());
    else return;
    e.preventDefault();
  });
  box.append(el("div", { class: "cal-foot" }, el("button", { type: "button", class: "btn btn-ghost", onclick: () => pick(todayIso()) }, t("today"))));
  const pop = popover(anchor, box, { className: "popover-cal" });
  draw();
  return pop;
}

/**
 * A date input: text you can type in any accepted form, plus the calendar button.
 * `get()` gives `{ value }` (ISO or null) or `{ error }`.
 */
export function dateInput({ value = null, label, onChange }) {
  const lang = language();
  const input = el("input", { class: "input date-input", value: value ? formatDate(value, lang) : "", placeholder: t("date_placeholder"), "aria-label": label, autocomplete: "off" });
  const button = el("button", { type: "button", class: "btn btn-ghost btn-icon date-button", tabindex: "-1", "aria-label": t("cal_open") }, icon("calendar"));
  const node = el("span", { class: "date-field" }, input, button);
  const get = () => parseDate(input.value, lang);
  const set = (iso) => {
    input.value = iso ? formatDate(iso, lang) : "";
    onChange?.();
  };
  const open = () => openCalendar(node, get().value, (iso) => {
    set(iso);
    input.focus();
  });
  button.addEventListener("click", open);
  input.addEventListener("keydown", (e) => {
    if (e.altKey && e.key === "ArrowDown") {
      e.preventDefault();
      open();
    }
  });
  input.addEventListener("input", () => onChange?.());
  return { node, input, get, set, focus: () => input.focus() };
}
