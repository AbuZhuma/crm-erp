import { test } from "node:test";
import assert from "node:assert/strict";
import { FIT_MAX, FIT_MIN, columnField, fitWidth } from "../js/screens/table-state.js";
import { isWhole, wholeOf } from "../js/screens/filter-panel.js";
import { listParams } from "../js/screens/filters.js";

test("a column is as wide as its content, within bounds", () => {
  const hours = fitWidth("Часов", ["2,0", "1,5", "10,0"]);
  const topic = fitWidth("Тема", ["Безударные гласные и чередование в корне"], { max: 420 });
  assert.ok(hours < 120, `short numbers stay narrow: ${hours}`);
  assert.ok(topic > 300, `long text gets room: ${topic}`);
  assert.equal(fitWidth("", []), FIT_MIN);
  assert.equal(fitWidth("A", ["x".repeat(500)]), FIT_MAX);
  assert.equal(fitWidth("A", ["x".repeat(500)], { max: 420 }), 420);
  // The header counts too: a long title over short values.
  assert.ok(fitWidth("Верно подряд", ["3"]) > fitWidth("№", ["3"]));
  // One long value among many short ones does not widen the column.
  const block = fitWidth("Блок", [...Array(19).fill("Орфография"), "Практическая грамматика и стилистика"]);
  assert.ok(block < 130, `${block}`);
  // A badge has its own padding.
  assert.ok(fitWidth("Статус", ["Не начата"], { badge: true }) > fitWidth("Статус", ["Не начата"]));
});

test("only whole conditions of the filter panel reach the table", () => {
  assert.equal(isWhole({ field: null, op: null, value: null }), false);
  assert.equal(isWhole({ field: "status", op: "eq", value: null }), false);
  assert.equal(isWhole({ field: "status", op: "eq", value: "" }), false);
  assert.equal(isWhole({ field: "status", op: "eq", value: "todo" }), true);
  assert.equal(isWhole({ field: "closed_on", op: "empty", value: null }), true);
  assert.equal(isWhole({ field: "done", op: "eq", value: false }), true);
  const rows = [
    { field: "status", op: "eq", value: "todo" },
    { field: "block", op: "eq", value: null },
    { field: "closed_on", op: "notempty", value: "stale" },
  ];
  assert.deepEqual(wholeOf(rows), [
    { field: "status", op: "eq", value: "todo" },
    { field: "closed_on", op: "notempty", value: null },
  ]);
});

test("page filters and own conditions both go to the server", () => {
  const state = { sort: "code", q: "", filters: wholeOf([{ field: "block", op: "eq", value: "spelling" }, { field: "closed_on", op: "empty", value: null }]) };
  const fixed = [{ field: "exam", op: "eq", value: "ort" }];
  assert.deepEqual(listParams(state, null, fixed), [
    ["sort", "code"],
    ["f.exam", "eq:ort"],
    ["f.block", "eq:spelling"],
    ["f.closed_on", "empty"],
  ]);
});

test("the widest columns give way when the columns do not fit", async () => {
  const { shrinkWidest } = await import("../js/screens/table-state.js");
  const widths = new Map([["code", 64], ["title", 360], ["block", 234], ["status", 109]]);
  const shown = ["code", "title", "block", "status"];
  assert.deepEqual(shrinkWidest(widths, shown, 1000), widths, "fits: unchanged");
  const a = shrinkWidest(widths, shown, 700);
  assert.equal(a.get("title"), 293);
  assert.equal(a.get("block"), 234);
  const b = shrinkWidest(new Map([["a", 400], ["b", 380], ["c", 100]]), ["a", "b", "c"], 700);
  assert.equal(b.get("a") + b.get("b") + b.get("c"), 700, "both wide ones give way");
  assert.ok(Math.abs(b.get("a") - b.get("b")) <= 1, `shared: ${b.get("a")} ${b.get("b")}`);
  const c = shrinkWidest(widths, shown, 300);
  assert.equal(c.get("title"), 240, "not below the least");
  assert.equal(c.get("code"), 64, "narrow ones untouched");
});

test("a clicked column names the form field the record opens at (docs/039)", () => {
  assert.equal(columnField({ id: "title", field: { id: "title", source: "fields" } }), "fields.title");
  assert.equal(columnField({ id: "mood", field: { id: "mood", source: "extra" } }), "extra.mood");
  // «Создано», «Изменено» and the like are not in the form: the record opens at the top.
  assert.equal(columnField({ id: "created_at" }), null);
  assert.equal(columnField(null), null);
});
