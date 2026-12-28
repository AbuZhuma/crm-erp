import { test } from "node:test";
import assert from "node:assert/strict";
import { use } from "../js/core/i18n.js";
import { useCatalog } from "../js/core/processes.js";
import { afterText, processGraph } from "../js/screens/process-scheme.js";
import { linksGraph } from "../js/screens/links/links-graph.js";

use("ru", { after_d: "{n} дн.", graph_creates: "создаёт", graph_step: "шаг «{step}»", graph_on_created: "новая запись", graph_kind_process: "процесс", graph_kind_rule: "правило" });

const approval = {
  id: "req.approval", title: { ru: "Согласование", en: "Approval" }, field: "status", initial: "draft",
  states: [{ id: "draft" }, { id: "review" }, { id: "paid", final: true }],
  transitions: [
    { id: "submit", title: { ru: "Отправить" }, from: ["draft"], to: "review" },
    { id: "pay", title: { ru: "Оплатить" }, from: ["review"], to: "paid" },
    { id: "expire", title: { ru: "Отменить" }, from: ["draft", "review"], to: "paid", after: "30d" },
  ],
};
const field = { options: [{ id: "draft", title: { ru: "Черновик" } }, { id: "review", title: { ru: "На согласовании" } }, { id: "paid", title: { ru: "Оплачена" } }] };

test("a process: states as boxes, a step from two states as two arrows", () => {
  const g = processGraph(approval, field, "review");
  assert.deepEqual(g.nodes.map((n) => [n.id, n.label, n.initial, n.final, n.current]), [
    ["draft", "Черновик", true, false, false],
    ["review", "На согласовании", false, false, true],
    ["paid", "Оплачена", false, true, false],
  ]);
  const timed = g.edges.filter((e) => e.kind === "timed");
  assert.deepEqual(timed.map((e) => [e.from, e.label]), [["draft", "Отменить · 30 дн."], ["review", "Отменить · 30 дн."]]);
  assert.equal(afterText("weird"), "weird");
});

test("a section's links: tables with fields and processes, a reference line from its field, a rule tied to a table of another section", () => {
  useCatalog({ processes: [approval] });
  const collections = new Map([
    ["req", { id: "req", section_id: "s1", name: "Заявки", schema: "req.request", position: 0, fields: [], processes: [{ process: "req.approval" }] }],
    ["pay", { id: "pay", section_id: "s1", name: "Платежи", schema: "req.payment", position: 1, fields: [], processes: [] }],
    ["far", { id: "far", section_id: "s2", name: "Журнал", schema: "notes.note", position: 0, fields: [], processes: [] }],
  ]);
  const schemas = new Map([
    ["req.request", { id: "req.request", title: { ru: "Заявка" }, fields: [], implements: [] }],
    ["req.payment", { id: "req.payment", title: { ru: "Платёж" }, fields: [{ id: "request", type: "core.ref", target: "req.request", title: { ru: "Заявка" } }], implements: [] }],
    ["notes.note", { id: "notes.note", title: { ru: "Заметка" }, fields: [], implements: [] }],
  ]);
  const rules = [
    { id: "r1", section_id: "s1", rule: "req.paid", enabled: true, targets: { payments: "pay", requests: "req" } },
    { id: "r2", section_id: "s1", rule: "notes.log", enabled: true, targets: { payments: "pay", notes: "far" } },
  ];
  const ruleDefs = new Map([
    ["req.paid", { title: { ru: "Оплата закрывает" }, trigger: { on: { event: "record.created", target: "payments" } }, do: [{ kind: "transition", process: "req.approval", transition: "pay", record: { field: "request" } }] }],
    ["notes.log", { title: { ru: "В журнал" }, trigger: { on: { event: "record.created", target: "payments" } }, do: [{ kind: "create", target: "notes" }] }],
  ]);
  const store = {
    collections, ruleDefs,
    sections: new Map([["s2", { name: "Склад" }]]),
    collectionsIn: (s) => [...collections.values()].filter((c) => c.section_id === s),
    schemaOf: (c) => schemas.get(c.schema),
    fits: (schema, target) => schema === target,
    rulesIn: (s) => rules.filter((r) => r.section_id === s),
  };
  const g = linksGraph(store, "s1");
  const node = (id) => g.nodes.find((n) => n.id === id);
  assert.equal(node("c:far").here, false);
  assert.equal(node("c:far").section, "Склад");
  assert.deepEqual(node("c:req").processes, ["Согласование"]);
  assert.deepEqual(node("c:pay").fields.map((f) => [f.id, f.locked]), [["request", true]]);
  const lines = g.edges.map((e) => `${e.kind} ${e.from}>${e.to}:${e.label ?? ""}`);
  assert.deepEqual(lines.sort(), [
    "ref c:pay>c:req:Заявка",
    "watch c:pay>r:r1:новая запись",
    "watch c:pay>r:r2:новая запись",
    "write r:r1>c:req:шаг «Оплатить»",
    "write r:r2>c:far:создаёт",
  ]);
  const ref = g.edges.find((e) => e.kind === "ref");
  assert.deepEqual([ref.coll, ref.field], ["pay", "request"]);
});
