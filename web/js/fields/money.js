// core.money: an exact amount and a currency. The currency list comes from the catalog
// (the server's list), narrowed by the field's `currencies`.

import { el } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { formatMoney, parseDecimal, formatDecimal } from "../core/format.js";
import { Select } from "../ui/select.js";

const LAST = "money-currency";
/** Asked for most here, so first in a list. */
const FREQUENT = ["KGS", "USD", "EUR", "RUB", "KZT", "CNY", "UZS", "TRY", "GBP"];

/**
 * Codes as options, the frequent first, then by code; searchable by name. `long`: the
 * label is "KGS — кыргызский сом", else the code with the name as a hint (next to an amount).
 */
export function currencyOptions(codes, lang, long = false) {
  let names = null;
  try {
    names = new Intl.DisplayNames([lang], { type: "currency" });
  } catch {
    // An old browser: the codes alone.
  }
  const option = (c) => {
    const name = names?.of(c);
    const known = name && name !== c ? name : "";
    return long && known ? { id: c, label: `${c} — ${known}` } : { id: c, label: c, hint: known };
  };
  const first = FREQUENT.filter((c) => codes.includes(c));
  const rest = codes.filter((c) => !first.includes(c)).sort();
  return [...first, ...rest].map(option);
}

/** core.currency: a code from the list (docs/027), never typed. */
export const currency = {
  format: (v) => v ?? "",
  editor(field, value, ctx) {
    const codes = field.currencies ?? ctx.store.catalog.currencies;
    const s = new Select({ options: currencyOptions(codes, ctx.lang, true), value, label: ctx.label, allowClear: !field.required, onChange: () => ctx.onChange?.() });
    return { node: s.node, get: () => ({ value: s.value }), set: (v) => s.set(v), focus: () => s.node.focus() };
  },
};

export default {
  align: "end",
  format: (v, f, ctx) => formatMoney(v, ctx.lang),
  editor(field, value, ctx) {
    const scale = field.scale ?? 2;
    const codes = field.currencies ?? ctx.store.catalog.currencies;
    const start = value?.currency ?? (codes.includes(localStorage.getItem(LAST)) ? localStorage.getItem(LAST) : codes.includes("KGS") ? "KGS" : codes[0]);
    const amount = el("input", { class: "input input-number", value: value ? formatDecimal(value.amount, ctx.lang) : "", inputmode: "decimal", "aria-label": ctx.label, autocomplete: "off" });
    const currency = new Select({ options: currencyOptions(codes, ctx.lang), value: start, label: t("currency"), allowClear: false, onChange: () => ctx.onChange?.() });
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
