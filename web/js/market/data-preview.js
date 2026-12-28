// What a data package becomes with the answers given (docs/079): asked of the server as
// the form changes, a moment after the last edit, and told in plain lines.

import { el, fill } from "../core/dom.js";
import { t } from "../core/i18n.js";
import { errorText } from "../core/errors.js";
import { formatDate } from "../core/format.js";
import * as api from "./api.js";

const PAUSE_MS = 400;

function time(minutes) {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  if (!h) return t("mk_data_m", { m });
  return m ? t("mk_data_hm", { h, m }) : t("mk_data_h", { h });
}

function problem(p) {
  if (p.code === "not_empty") return t("mk_data_not_empty", { tables: p.tables.join(", ") });
  return errorText(p);
}

/** The preview's lines; `blocked` is true when installing would be refused. */
export function lines(r, lang) {
  const s = r.summary;
  if (!s) return [];
  const out = [t("mk_data_span", { start: formatDate(s.start, lang), end: formatDate(s.end, lang), weeks: s.weeks })];
  if (s.exam) out.push(t("mk_data_exam", { date: formatDate(s.exam, lang) }));
  if (s.days.length) out.push(t("mk_data_days", { parts: s.days.map((d) => `${d.from}–${d.to}: ${time(d.minutes)}`).join("; ") }));
  if (s.reserved) out.push(t("mk_data_reserved", { n: s.reserved, hours: Math.round(s.reserved_hours * 10) / 10 }));
  if (s.over_weeks) out.push(t("mk_data_over", { n: s.over_weeks }));
  out.push(t("mk_data_records", { n: s.records, tables: s.tables.map((x) => `${x.name} ${x.records}`).join(", ") }));
  if (r.weeks_added) out.push(t("mk_data_weeks_added", { n: r.weeks_added }));
  if (r.skipped?.length) out.push(t("mk_data_skipped", { tables: r.skipped.join(", ") }));
  return out;
}

/**
 * A box under the form: `update(body)` asks again with `{ answers, workspace?, section? }`;
 * `blocked()` is true while the last answer says the install would be refused.
 */
export function previewBox(buildId, lang) {
  const node = el("div", { class: "mk-data-preview", role: "status", "aria-live": "polite" });
  let timer = null;
  let asked = 0;
  let stop = false;
  const run = async (body) => {
    const mine = ++asked;
    try {
      const r = await api.preview(buildId, body);
      if (mine !== asked) return;
      stop = r.problems.length > 0;
      fill(
        node,
        r.summary ? el("ul", { class: "mk-data-lines" }, lines(r, lang).map((x) => el("li", {}, x))) : null,
        r.problems.length ? el("div", { class: "message message-warning mk-data-problems" }, r.problems.map((p) => el("p", {}, problem(p)))) : null,
      );
    } catch (e) {
      if (mine !== asked) return;
      stop = true;
      fill(node, el("p", { class: "message message-error" }, errorText(e)));
    }
  };
  return {
    node,
    update: (body) => {
      clearTimeout(timer);
      if (!body) return;
      timer = setTimeout(() => run(body), PAUSE_MS);
    },
    blocked: () => stop,
  };
}
