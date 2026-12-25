// The range of days a page's widgets show (docs/027): one click for today, the last 7 or
// 30 days, this week, month, quarter or year, all the time, or own dates. "As set" keeps
// each widget's own default. Remembered per page on this device. Widgets with their own
// range in the builder keep it. Downloading the page and resetting the range live in the
// "⋯" menu at the right end (docs/032).

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatDate } from "../core/format.js";
import { dateInput } from "../ui/datepicker.js";
import { menuButton } from "../ui/menu.js";
import { styles } from "../ui/styles.js";
import { dayIn, presetRange, PRESETS, rangeParams } from "../core/ranges.js";

const KEY = (page) => `crm-range:${page}`;
const DEFAULT = "default";

function saved(page) {
  try {
    return JSON.parse(localStorage.getItem(KEY(page)) ?? "null");
  } catch {
    return null;
  }
}

export class RangeBar {
  /** `onChange(range)`: the widgets ask again; `onSave()`, when given, downloads the page. */
  constructor(app, pageId, onChange, onSave = null) {
    this.app = app;
    this.pageId = pageId;
    this.onChange = onChange;
    this.onSave = onSave;
    this.choice = saved(pageId) ?? { key: DEFAULT };
    this.node = el("div", { class: "range-bar", role: "group", "aria-label": t("range_label") });
    this.range = this.compute();
    styles("analytics");
    this.draw();
  }

  /** The range for widgets: `{ key, from, to, all, today, params }`, or null for their own. */
  compute() {
    const today = dayIn(this.app.ctx.tz);
    const c = this.choice;
    const r = c.key === "custom" ? { from: c.from, to: c.to } : presetRange(c.key, today);
    if (!r) return null;
    return { key: c.key, ...r, today, params: rangeParams(r) };
  }

  pick(choice) {
    this.choice = choice;
    this.dates = null;
    if (choice.key === DEFAULT) localStorage.removeItem(KEY(this.pageId));
    else localStorage.setItem(KEY(this.pageId), JSON.stringify(choice));
    this.range = this.compute();
    this.draw();
    this.onChange(this.range);
  }

  draw() {
    const { lang } = this.app.ctx;
    const keys = [DEFAULT, ...PRESETS, "custom"];
    const buttons = keys.map((key) =>
      el(
        "button",
        {
          type: "button",
          "aria-pressed": String(this.choice.key === key),
          onclick: () => (key === "custom" ? this.custom() : this.pick({ key })),
        },
        t(`range_${key}`),
      ),
    );
    const r = this.range;
    const text = r && !r.all ? (r.from === r.to ? formatDate(r.from, lang) : `${formatDate(r.from, lang)} – ${formatDate(r.to, lang)}`) : "";
    const more = menuButton(t("view_more"), () => this.menu(), "btn btn-ghost btn-icon range-more");
    const parts = [el("span", { class: "segmented" }, buttons), this.dates, text && !this.dates ? el("span", { class: "range-text" }, text) : null, more];
    this.node.replaceChildren(...parts.filter(Boolean));
  }

  menu() {
    return [
      this.onSave ? { label: t("export_xlsx"), icon: "download", run: () => this.onSave() } : null,
      { label: t("range_reset"), disabled: this.choice.key === DEFAULT, run: () => this.pick({ key: DEFAULT }) },
    ];
  }

  /** Own dates: two fields, applied when both are right. */
  custom() {
    const now = this.range ?? presetRange("d30", dayIn(this.app.ctx.tz));
    const apply = () => {
      const a = from.get();
      const b = to.get();
      if (a.error || b.error || !a.value || !b.value || a.value > b.value) return;
      this.pick({ key: "custom", from: a.value, to: b.value });
    };
    const from = dateInput({ value: now.from ?? null, label: t("widget_from") });
    const to = dateInput({ value: now.to ?? null, label: t("widget_to") });
    for (const d of [from, to]) d.input.addEventListener("change", apply);
    this.dates = el("span", { class: "range-dates" }, from.node, "–", to.node, el("button", { type: "button", class: "btn btn-small", onclick: apply }, t("apply")));
    this.draw();
    from.focus();
  }
}
