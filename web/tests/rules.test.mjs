import { test } from "node:test";
import assert from "node:assert/strict";
import { defaultTargets, ruleStatus, targetChoices, triggerText } from "../js/core/rules.js";

test("an event names the table bound to its target", () => {
  const out = triggerText({ on: { event: "record.created", target: "payments" } }, (k) => `T:${k}`);
  assert.deepEqual(out, { key: "rule_on_created", vars: { target: "T:payments" } });
  assert.equal(triggerText({ on: { event: "process.transitioned", target: "x" } }).key, "rule_on_transitioned");
});

test("schedules say how often, with days in week order", () => {
  assert.deepEqual(triggerText({ schedule: { every: "day", at: "09:00", interval: 1 } }), { key: "rule_every_day", vars: { at: "09:00", n: 1 } });
  const week = triggerText({ schedule: { every: "week", at: "08:30", interval: 2, days: ["fri", "mon"] } });
  assert.equal(week.key, "rule_every_week_n");
  assert.deepEqual(week.vars.days, ["mon", "fri"]);
  assert.equal(triggerText({ schedule: { every: "month", at: "10:00", interval: 1, day: 31 } }).vars.day, 31);
  assert.equal(triggerText(null).key, "rule_trigger_unknown");
});

const colls = [
  { id: "far", section_id: "s2", schema: "requests.payment", position: 1 },
  { id: "own2", section_id: "s1", schema: "requests.payment", position: 2 },
  { id: "own1", section_id: "s1", schema: "requests.payment", position: 1 },
  { id: "other", section_id: "s1", schema: "notes.note", position: 0 },
];
const fits = (schema, req) => schema === req;

test("tables of the section come first, then the others", () => {
  assert.deepEqual(targetChoices(colls, "s1", "requests.payment", fits).map((c) => c.id), ["own1", "own2", "far"]);
  assert.deepEqual(targetChoices(colls, "s1", "none", fits), []);
});

test("the binding offered keeps what is there, else the first table", () => {
  const def = { targets: [{ key: "pay" }, { key: "none" }] };
  const choices = { pay: targetChoices(colls, "s1", "requests.payment", fits), none: [] };
  assert.deepEqual(defaultTargets(def, choices), { pay: "own1", none: null });
  assert.deepEqual(defaultTargets(def, choices, { pay: "far" }), { pay: "far", none: null });
  assert.deepEqual(defaultTargets(def, choices, { pay: "gone" }), { pay: "own1", none: null });
});

test("a rule the server turned off is stopped, not just off", () => {
  assert.equal(ruleStatus({ enabled: true }), "on");
  assert.equal(ruleStatus({ enabled: false }), "off");
  assert.equal(ruleStatus({ enabled: false, stopped: { code: "no_permission" } }), "stopped");
});
