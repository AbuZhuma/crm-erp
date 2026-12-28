// Rules in the builder (docs/021): turn one on with its targets and time zone, see how it
// is doing, turn it off or bind it to other tables. A rule acts as the member who turned
// it on last; the properties say who that is.

import * as api from "../../core/api.js";
import { el, fill } from "../../core/dom.js";
import { t, title } from "../../core/i18n.js";
import { errorText } from "../../core/errors.js";
import { formatDateTime } from "../../core/format.js";
import { defaultTargets, ruleStatus, targetChoices, triggerText } from "../../core/rules.js";
import { openDialog } from "../../ui/dialog.js";
import { Select } from "../../ui/select.js";
import { toast } from "../../ui/toast.js";
import { actionList, prop } from "./props.js";
import { READY, readyOptions, tableFor, targetLabel } from "./actions.js";
import { detailTitle } from "./names.js";
import { showMade } from "./place.js";

const RUNS_SHOWN = 10;

/** Week days in the interface language, from a known Monday (2024-01-01). */
function dayNames(days, lang) {
  const week = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
  const fmt = new Intl.DateTimeFormat(lang, { weekday: "short", timeZone: "UTC" });
  return days.map((d) => fmt.format(Date.UTC(2024, 0, 1 + week.indexOf(d)))).join(", ");
}

/**
 * When the rule runs, in words; targets named by the tables they are bound to, or by the
 * kind of table they ask for (a new ready one to be made, or none chosen yet).
 */
export function whenText(b, def, row = null) {
  const { store } = b;
  const kindOf = (key) => {
    const value = row?.targets?.[key] ?? "";
    if (value.startsWith(READY)) return value.slice(READY.length);
    return def.targets.find((tg) => tg.key === key)?.requires ?? key;
  };
  const name = (key) => store.collections.get(row?.targets?.[key])?.name ?? [kindOf(key)].flat().map((r) => detailTitle(store, r)).join(", ");
  const { key, vars } = triggerText(def.trigger, name);
  return t(key, { ...vars, days: vars.days ? dayNames(vars.days, b.app.ctx.lang) : "" });
}

function zones(current) {
  const all = typeof Intl.supportedValuesOf === "function" ? Intl.supportedValuesOf("timeZone") : [];
  const list = all.includes(current) ? all : [current, ...all];
  return list.map((z) => ({ id: z, label: z }));
}

/**
 * The dialog of targets and time zone. `row`: the rule as it is, to change it; none to
 * turn it on. `save(input)` sends it; a refusal shows in the dialog.
 */
function targetsDialog(b, def, row, save) {
  const { store } = b;
  const all = [...store.collections.values()];
  const choices = Object.fromEntries(def.targets.map((tg) => [tg.key, targetChoices(all, b.id, tg.requires, (s, r) => store.fits(s, r))]));
  const chosen = defaultTargets(def, choices, row?.targets);
  const selects = def.targets.map((tg) => {
    const options = choices[tg.key].map((c) => ({ id: c.id, label: c.name, hint: c.section_id === b.id ? t("target_this_section") : (store.sections.get(c.section_id)?.name ?? t("section_hidden")) }));
    options.push(...readyOptions(b, tg.requires));
    const select = new Select({ options, value: chosen[tg.key], label: targetLabel(store, tg, def.targets), allowClear: false, empty: options.length ? t("choose") : t("rule_target_none"), onChange: () => showWhen() });
    const label = el("span", { class: "field-label" }, targetLabel(store, tg, def.targets));
    return { key: tg.key, select, node: el("label", { class: "field" }, label, select.node) };
  });
  const tz = row?.timezone ?? b.app.ctx.tz;
  const zone = new Select({ options: zones(tz), value: tz, label: t("timezone"), allowClear: false });
  const error = el("p", { class: "field-error", role: "alert" });
  // The words name the tables chosen, as they change.
  const when = el("p", { class: "text-muted" });
  const showWhen = () => (when.textContent = whenText(b, def, { targets: Object.fromEntries(selects.map((s) => [s.key, s.select.value])) }));
  showWhen();
  const run = async () => {
    if (selects.some((s) => !s.select.value)) return (error.textContent = t("rule_targets_needed")), false;
    try {
      // New ready tables chosen are made first; once made, they stay chosen.
      const made = [];
      const targets = {};
      for (const s of selects) {
        targets[s.key] = await tableFor(store, b.id, s.select.value, made);
        if (made.length && s.select.value !== targets[s.key]) {
          s.select.remember({ id: targets[s.key], label: made.at(-1).name });
          s.select.set(targets[s.key]);
        }
      }
      const done = await save({ targets, timezone: zone.value });
      await showMade(b, made);
      return done;
    } catch (e) {
      error.textContent = errorText(e);
      return false;
    }
  };
  return openDialog({
    title: title(def.title),
    body: el(
      "div",
      { class: "form" },
      when,
      selects.map((s) => s.node),
      def.trigger.schedule ? el("label", { class: "field" }, el("span", { class: "field-label" }, t("timezone")), zone.node) : null,
      el("p", { class: "text-muted" }, t("rule_acts_as_you")),
      error,
    ),
    actions: [{ label: t("cancel") }, { label: row ? t("save") : t("rule_enable"), primary: true, run }],
  });
}

/** Turn a rule of the catalog on in the builder's section and choose it. */
export async function enableRule(b, ruleId) {
  const def = b.store.ruleDefs.get(ruleId);
  if (!def) return;
  await targetsDialog(b, def, null, async (input) => {
    const row = await api.post(b.store.path(`/sections/${b.id}/rules`), { rule: ruleId, ...input });
    b.store.putRule(row);
    b.select({ kind: "rule", id: row.id });
    return true;
  });
}

async function change(b, row, input) {
  const next = await api.patch(b.store.path(`/rules/${row.id}`), { revision: row.revision, ...input });
  b.store.putRule(next);
  return next;
}

async function toggle(b, row, enabled) {
  try {
    await change(b, row, { enabled });
    toast(t(enabled ? "rule_turned_on" : "rule_turned_off", { rule: title(b.store.ruleDefs.get(row.rule)?.title) }));
  } catch (e) {
    toast(errorText(e), { kind: "error" });
  }
}

const STATUS_CLASS = { on: "badge-ok", off: "", stopped: "badge-danger" };

export function statusBadge(row) {
  const status = ruleStatus(row);
  return el("span", { class: `badge ${STATUS_CLASS[status]}` }, t(`rule_${status}`));
}

/** The properties of a rule turned on in the section. */
export function ruleProps(b, row) {
  const { store } = b;
  const def = store.ruleDefs.get(row.rule);
  if (!def) return el("p", { class: "message message-warning" }, t("rule_gone", { rule: row.rule }));
  const status = ruleStatus(row);
  const runs = el("div", { class: "rule-runs" }, el("p", { class: "text-muted" }, t("loading")));
  showRuns(b, row, runs);
  const targetRows = def.targets.map((tg) => prop(targetLabel(store, tg, def.targets), store.collections.get(row.targets[tg.key])?.name ?? t("rule_target_hidden")));
  return el(
    "div",
    { class: "props" },
    el("h3", { class: "props-title" }, title(def.title)),
    prop(t("rule_status"), statusBadge(row)),
    row.stopped ? el("p", { class: "message message-error" }, t("rule_stopped_why", { why: errorText(row.stopped) })) : null,
    prop(t("rule_when"), whenText(b, def, row)),
    def.trigger.schedule ? prop(t("timezone"), row.timezone) : null,
    prop(t(status === "on" ? "rule_acts_as" : "rule_acted_as"), store.memberName(row.enabled_by)),
    el("h4", { class: "props-sub" }, t("rule_targets")),
    targetRows,
    actionList([
      status === "on" ? { label: t("rule_disable"), run: () => toggle(b, row, false) } : { label: t("rule_enable"), run: () => toggle(b, row, true) },
      { label: t("rule_change_targets"), run: () => targetsDialog(b, def, row, async (input) => (await change(b, row, input), true)) },
    ]),
    status === "on" && row.enabled_by !== store.mine.member_id ? el("p", { class: "text-muted" }, t("rule_takeover")) : null,
    el("h4", { class: "props-sub" }, t("rule_runs")),
    runs,
  );
}

async function showRuns(b, row, node) {
  const { lang, tz } = b.app.ctx;
  try {
    const list = (await api.get(b.store.path(`/rules/${row.id}/runs`))).slice(0, RUNS_SHOWN);
    if (!list.length) return fill(node, el("p", { class: "text-muted" }, t("rule_runs_none")));
    fill(
      node,
      el(
        "ol",
        { class: "rule-run-list" },
        list.map((r) =>
          el(
            "li",
            { class: `rule-run rule-run-${r.status}` },
            el("time", { class: "text-muted", datetime: r.at }, formatDateTime(r.at, lang, tz)),
            el("span", { class: "rule-run-status" }, t(`run_${r.status}`)),
            r.made.length ? el("span", { class: "text-muted" }, t("run_made_n", { n: r.made.length })) : null,
            r.code ? el("span", { class: "rule-run-why" }, errorText(r)) : null,
          ),
        ),
      ),
    );
  } catch (e) {
    fill(node, el("p", { class: "message message-error" }, errorText(e)));
  }
}
