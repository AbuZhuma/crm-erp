// core.money: an exact amount and a currency. The currency list comes from the catalog
// (the server's list), narrowed by the field's `currencies`.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatMoney, parseDecimal, formatDecimal } from "../core/format.js";
import { Select } from "../ui/select.js";

const LAST = "money-currency";

export default {
  align: "end",
  format: (v, f, ctx) => formatMoney(v, ctx.lang),
  editor(field, value, ctx) {
    const scale = field.scale ?? 2;
    const codes = field.currencies ?? ctx.store.catalog.currencies;
    const start = value?.currency ?? (codes.includes(localStorage.getItem(LAST)) ? localStorage.getItem(LAST) : codes.includes("KGS") ? "KGS" : codes[0]);
    const amount = el("input", { class: "input input-number", value: value ? formatDecimal(value.amount, ctx.lang) : "", inputmode: "decimal", "aria-label": ctx.label, autocomplete: "off" });
    const currency = new Select({ options: codes.map((c) => ({ id: c, label: c })), value: start, label: t("currency"), allowClear: false, onChange: () => ctx.onChange?.() });
    amount.addEventListener("input", () => ctx.onChange?.());
    return {
      node: el("span", { class: "money-field" }, amount, currency.node),
      get() {
        const r = parseDecimal(amount.value, scale, ctx.lang);
        if (r.error || r.value === null) return r;
        if (!currency.value) return { error: "v_currency" };
        localStorage.setItem(LAST, currency.value);
        return { value: { amount: r.value, currency: currency.value } };
      },
      set(v) {
        amount.value = v ? formatDecimal(v.amount, ctx.lang) : "";
        if (v) currency.set(v.currency);
      },
      focus: () => amount.focus(),
    };
  },
};
