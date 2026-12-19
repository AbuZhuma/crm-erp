import { test } from "node:test";
import assert from "node:assert/strict";
import { use } from "../js/core/i18n.js";
import * as p from "../js/core/processes.js";

const approval = {
  id: "requests.approval",
  title: { ru: "Согласование", en: "Approval" },
  field: "status",
  initial: "draft",
  states: [
    { id: "draft", edit: true, final: false },
    { id: "review", edit: ["purpose"], final: false },
    { id: "paid", edit: false, final: true },
  ],
  transitions: [
    { id: "submit", title: { en: "Submit" }, from: ["draft"], to: "review", needs: ["title"], when: [], comment: "none", permission: "process.requests.approval.submit" },
    { id: "pay", title: { en: "Pay" }, from: ["review"], to: "paid", needs: [], when: [{ field: "amount", op: "gt", value: "0" }], comment: "none", permission: "process.requests.approval.pay" },
    { id: "expire", title: { en: "Expire" }, from: ["draft"], to: "paid", needs: [], when: [], comment: "none", after: "30d" },
  ],
};

const fields = [
  { id: "title", type: "core.text", source: "fields" },
  { id: "amount", type: "core.money", source: "fields", scale: 2 },
  { id: "status", type: "core.choice", source: "fields" },
];

use("en", { atom_process_all: "All steps", atom_process_any: "{process}: all" });
p.useCatalog({ processes: [approval] });

test("step atoms split into process and step", () => {
  assert.deepEqual(p.splitAtom("process.requests.approval.submit"), ["requests.approval", "submit"]);
  assert.deepEqual(p.splitAtom("process.requests.approval.*"), ["requests.approval", "*"]);
  assert.equal(p.splitAtom("process.*"), null);
  assert.equal(p.splitAtom("records.read"), null);
});

test("step atoms read as people's words", () => {
  assert.equal(p.stepAtomLabel("process.*"), "All steps");
  assert.equal(p.stepAtomLabel("process.requests.approval.*"), "Approval: all");
  assert.equal(p.stepAtomLabel("process.requests.approval.pay"), "Approval: Pay");
  assert.equal(p.stepAtomLabel("process.gone.flow.go"), "gone.flow: go");
  assert.equal(p.stepAtomLabel("records.read"), null);
});

test("timed steps are not offered to people", () => {
  assert.deepEqual(p.manualSteps(approval).map((s) => s.id), ["submit", "pay"]);
});

test("states decide what may be changed by hand", () => {
  assert.equal(p.stateLets(approval, "draft", "status"), false);
  assert.equal(p.stateLets(approval, "draft", "title"), true);
  assert.equal(p.stateLets(approval, "review", "purpose"), true);
  assert.equal(p.stateLets(approval, "review", "title"), false);
  // A user field is not in the process's list: open only where everything is.
  assert.equal(p.stateLets(approval, "review", "purpose", "extra"), false);
  assert.equal(p.stateLets(approval, "draft", "status", "extra"), true);
  assert.equal(p.stateLets(approval, "paid", "title"), false);
});

test("the reason a step cannot be taken", () => {
  const [submit, pay] = approval.transitions;
  const base = { p: approval, can: true, fields, online: true, lockedByOther: false };
  const draft = { id: "r1", fields: { status: "draft", title: "Chairs" } };
  assert.equal(p.stepBlocker({ ...base, record: draft, step: submit }), null);
  assert.deepEqual(p.stepBlocker({ ...base, record: draft, step: pay }), { key: "step_wrong_state" });
  assert.deepEqual(p.stepBlocker({ ...base, can: false, record: draft, step: submit }), { key: "step_no_right" });
  assert.deepEqual(p.stepBlocker({ ...base, record: { ...draft, deleted_at: 1 }, step: submit }), { key: "record_in_trash" });
  assert.deepEqual(p.stepBlocker({ ...base, lockedByOther: true, record: draft, step: submit }), { key: "err_locked" });
  assert.deepEqual(p.stepBlocker({ ...base, online: false, record: draft, step: submit }), { key: "step_offline" });
  assert.deepEqual(p.stepBlocker({ ...base, record: { id: "r2", fields: { status: "draft", title: "" } }, step: submit }), { key: "step_needs", field: "title" });
  const review = (amount) => ({ id: "r3", fields: { status: "review", amount } });
  assert.equal(p.stepBlocker({ ...base, record: review("10.00"), step: pay }), null);
  assert.deepEqual(p.stepBlocker({ ...base, record: review("0.00"), step: pay }), { key: "step_when" });
});

test("state titles follow the process's order", () => {
  const field = { options: [{ id: "paid", title: { en: "Paid" } }, { id: "draft", title: { en: "Draft" } }] };
  assert.deepEqual(p.stateTitles(approval, field), [
    { id: "draft", title: "Draft", final: false },
    { id: "review", title: "review", final: false },
    { id: "paid", title: "Paid", final: true },
  ]);
});
