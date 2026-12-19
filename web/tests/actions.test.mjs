import { test } from "node:test";
import assert from "node:assert/strict";
import { use } from "../js/core/i18n.js";
import { actionAtomLabel, actionBlocker, isActionAtom, useActions } from "../js/core/actions.js";

const pay = {
  id: "requests.make_payment",
  title: { ru: "Оплатить", en: "Make a payment" },
  on: "record",
  requires: "requests.request",
  where: [{ field: "status", op: "eq", value: "approved" }],
  needs: ["amount"],
  input: [{ id: "paid_on", type: "core.date", required: true }],
  targets: [{ key: "payments", requires: "requests.payment" }],
};

const fields = [
  { id: "amount", type: "core.money", source: "fields", scale: 2 },
  { id: "status", type: "core.choice", source: "fields" },
];

const record = (over = {}) => ({ id: "r1", revision: 1, fields: { amount: "10.00", status: "approved", ...over } });
const base = { def: pay, can: true, fields, online: true, lockedByOther: false, me: "m1" };

use("en", { atom_action_all: "Every action", atom_action: "Action “{action}”" });
useActions({ actions: [pay] });

test("action atoms read as people's words", () => {
  assert.ok(isActionAtom("action.*"));
  assert.ok(!isActionAtom("records.read"));
  assert.equal(actionAtomLabel("action.*"), "Every action");
  assert.equal(actionAtomLabel("action.requests.make_payment"), "Action “Make a payment”");
  assert.equal(actionAtomLabel("action.gone.thing"), "Action “gone.thing”");
  assert.equal(actionAtomLabel("process.*"), null);
});

test("an action runs on a record that meets it", () => {
  assert.equal(actionBlocker({ ...base, record: record() }), null);
});

test("each reason why an action cannot run, first one first", () => {
  assert.deepEqual(actionBlocker({ ...base, record: record(), can: false }), { key: "action_no_right" });
  assert.deepEqual(actionBlocker({ ...base, record: { ...record(), deleted_at: "2026-12-19T00:00:00Z" } }), { key: "record_in_trash" });
  assert.deepEqual(actionBlocker({ ...base, record: record(), lockedByOther: true }), { key: "err_locked" });
  assert.deepEqual(actionBlocker({ ...base, record: record(), online: false }), { key: "action_offline" });
  assert.deepEqual(actionBlocker({ ...base, record: record({ amount: null }) }), { key: "action_needs", field: "amount" });
  assert.deepEqual(actionBlocker({ ...base, record: record({ status: "draft" }) }), { key: "action_where" });
});

test("a table's action has no record to check", () => {
  assert.equal(actionBlocker({ ...base, def: { ...pay, on: "collection" }, record: null }), null);
});
