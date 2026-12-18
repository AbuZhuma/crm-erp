// Interface strings for scripts. They come from the server (`i18n/ui_*.rs`) once per
// version and language and are cached by the browser for good.

let strings = {};
let lang = "ru";

export async function load(version, code) {
  lang = code;
  const resp = await fetch(`/ui/${version}/strings/${code}`, { credentials: "same-origin" });
  if (resp.ok) strings = await resp.json();
}

/** For tests and pages that already have the strings. */
export function use(code, map) {
  lang = code;
  strings = map;
}

export const language = () => lang;

/** t("rows", { n: 5 }): the string with `{n}` replaced; the key itself if it is missing. */
export function t(key, params) {
  let s = strings[key] ?? key;
  if (params) for (const [k, v] of Object.entries(params)) s = s.replaceAll(`{${k}}`, String(v));
  return s;
}

/** A title from a package file (`{ru, en}`) or a plain one a user typed. */
export function title(value) {
  if (value && typeof value === "object") return value[lang] ?? value.en ?? value.ru ?? "";
  return value ?? "";
}
