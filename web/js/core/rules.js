// Rules of the packages as people read them (docs/021): what sets a rule off, and which
// tables may stand for its targets. Pure functions over plain data, tested with
// `node --test`.

const WEEK = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/**
 * When a rule runs, as `{ key, vars }` for `t()`: an event on a target ("rule_on_created",
 * target name) or a schedule ("rule_every_day" and the like, with the time).
 */
export function triggerText(trigger, targetName = (key) => key) {
  if (trigger?.on) {
    const kind = trigger.on.event.replace(/^record\./, "").replace(/^process\./, "");
    return { key: `rule_on_${kind}`, vars: { target: targetName(trigger.on.target) } };
  }
  const s = trigger?.schedule;
  if (!s) return { key: "rule_trigger_unknown", vars: {} };
  const vars = { at: s.at, n: s.interval ?? 1 };
  if (s.every === "week") vars.days = (s.days ?? []).slice().sort((a, b) => WEEK.indexOf(a) - WEEK.indexOf(b));
  if (s.every === "month") vars.day = s.day;
  const every = (s.interval ?? 1) > 1 ? `rule_every_${s.every}_n` : `rule_every_${s.every}`;
  return { key: every, vars };
}

/**
 * Tables that may stand for a target: those whose schema gives what it requires, the
 * section's own first, then the others by section. `fits(schema, requires)` decides.
 */
export function targetChoices(collections, sectionId, requires, fits) {
  const ok = collections.filter((c) => fits(c.schema, requires));
  const own = ok.filter((c) => c.section_id === sectionId).sort((a, b) => a.position - b.position);
  const other = ok.filter((c) => c.section_id !== sectionId).sort((a, b) => a.section_id.localeCompare(b.section_id) || a.position - b.position);
  return [...own, ...other];
}

/** The binding to offer first: the current one, else each target's first own table. */
export function defaultTargets(def, choices, current = {}) {
  const out = {};
  for (const t of def.targets) {
    const list = choices[t.key] ?? [];
    out[t.key] = list.some((c) => c.id === current[t.key]) ? current[t.key] : (list[0]?.id ?? null);
  }
  return out;
}

/** "on", "off" or "stopped" (the server turned it off: its member lost a right). */
export function ruleStatus(row) {
  if (row.enabled) return "on";
  return row.stopped ? "stopped" : "off";
}
