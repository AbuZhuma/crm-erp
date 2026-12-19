import { test } from "node:test";
import assert from "node:assert/strict";
import { layout, wrapText } from "../js/ui/graph-layout.js";

const size = () => ({ w: 100, h: 32 });
const run = (ids, pairs, extra = {}) => layout({ nodes: ids.map((id) => ({ id })), edges: pairs.map(([from, to, label]) => ({ from, to, label })), size, ...extra });
const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

test("a chain goes left to right, one layer each", () => {
  const g = run(["a", "b", "c"], [["a", "b"], ["b", "c"]]);
  const [a, b, c] = ["a", "b", "c"].map((id) => g.nodes.get(id));
  assert.deepEqual([a.layer, b.layer, c.layer], [0, 1, 2]);
  assert.ok(a.x + a.w < b.x && b.x + b.w < c.x);
  assert.equal(a.y, c.y, "a straight chain stays on one line");
});

test("a step back to an earlier state is drawn right to left", () => {
  const g = run(["draft", "review", "rejected"], [["draft", "review"], ["review", "rejected"], ["rejected", "draft"]]);
  assert.deepEqual(["draft", "review", "rejected"].map((id) => g.nodes.get(id).layer), [0, 1, 2]);
  const backLine = g.edges.find((e) => e.edge.from === "rejected");
  assert.ok(backLine.back);
  assert.ok(backLine.points[0].x > backLine.points.at(-1).x, "it starts at the right");
  assert.equal(backLine.points.length, 2 * 2 + 2, "through one place in the middle layer");
});

test("lines that can avoid crossing do not cross", () => {
  // In the given order a→d and b→c cross; the order inside the layer fixes it.
  const g = run(["a", "b", "c", "d"], [["a", "d"], ["b", "c"]]);
  const y = (id) => g.nodes.get(id).y;
  assert.equal(Math.sign(y("a") - y("b")), Math.sign(y("d") - y("c")));
});

test("a long line passes through a place in each layer it crosses", () => {
  const g = run(["a", "b", "c", "d"], [["a", "b"], ["b", "c"], ["c", "d"], ["a", "d"]]);
  const long = g.edges.find((e) => e.edge.from === "a" && e.edge.to === "d");
  assert.equal(long.points.length, 2 * 3 + 2);
  for (const id of ["b", "c"]) {
    const n = g.nodes.get(id);
    const inColumn = long.points.filter((p) => p.x >= n.x && p.x <= n.x + n.w);
    assert.ok(inColumn.every((p) => p.y < n.y || p.y > n.y + n.h), `it does not cut through ${id}`);
  }
});

test("gaps are as wide as their labels, and labels in one gap do not touch", () => {
  const labelSize = (e) => (e.label ? { w: e.label.length * 7, h: 16 } : null);
  const g = run(["s", "x", "y"], [["s", "x", "a rather long step name"], ["s", "y", "another long one"]], { labelSize });
  const s = g.nodes.get("s");
  const x = g.nodes.get("x");
  assert.ok(x.x - (s.x + s.w) >= "a rather long step name".length * 7);
  const [l1, l2] = g.edges.map((e) => e.label);
  assert.ok(!overlap(l1, l2));
  for (const l of [l1, l2]) for (const n of g.nodes.values()) assert.ok(!overlap(l, n), "labels stay off the boxes");
});

test("fifty boxes: none overlap, laid out in under 50 ms", () => {
  let seed = 7;
  const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  const ids = Array.from({ length: 50 }, (_, i) => `n${i}`);
  const pairs = [];
  for (let i = 1; i < 50; i++) pairs.push([ids[Math.floor(rnd() * i)], ids[i], `step ${i}`]);
  for (let k = 0; k < 25; k++) pairs.push([ids[Math.floor(rnd() * 50)], ids[Math.floor(rnd() * 50)], `extra ${k}`]);
  const sizes = (n) => ({ w: 60 + (Number(n.id.slice(1)) % 5) * 20, h: 32 });
  const labelSize = (e) => ({ w: e.label.length * 7, h: 16 });
  const t0 = performance.now();
  const g = layout({ nodes: ids.map((id) => ({ id })), edges: pairs.map(([from, to, label]) => ({ from, to, label })), size: sizes, labelSize });
  const ms = performance.now() - t0;
  assert.ok(ms < 50, `took ${ms.toFixed(1)} ms`);
  const boxes = [...g.nodes.values()];
  for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) assert.ok(!overlap(boxes[i], boxes[j]), `${boxes[i].id} and ${boxes[j].id}`);
  for (const b of boxes) assert.ok(b.x + b.w <= g.width && b.y + b.h <= g.height);
});

test("text wraps by words", () => {
  const measure = (s) => s.length * 10;
  assert.deepEqual(wrapText("Отправить на согласование", 120, measure), ["Отправить на", "согласование"]);
  assert.deepEqual(wrapText("Одобрить", 120, measure), ["Одобрить"]);
  assert.deepEqual(wrapText("", 120, measure), [""]);
});

test("a label keeps off the other lines of its gap", () => {
  const states = ["draft", "review", "approved", "rejected", "paid", "cancelled"];
  const steps = [["draft", "review", "Submit for review"], ["review", "approved", "Approve"], ["review", "rejected", "Reject"], ["rejected", "draft", "Back to draft"], ["approved", "paid", "Mark as paid"], ["draft", "cancelled", "Cancel, Expire · 30 d"], ["rejected", "cancelled", "Cancel"]];
  const labelSize = (e) => ({ w: e.label.length * 7, h: 32 });
  const g = run(states, steps, { labelSize });
  for (const line of g.edges) {
    const l = line.label;
    for (const other of g.edges) {
      if (other === line) continue;
      for (const c of other.curves) if (c.gap === line.gap) assert.ok(c.y <= l.y || c.y >= l.y + l.h, `"${line.edge.label}" covers the line ${other.edge.from}→${other.edge.to}`);
    }
  }
});
