import { test } from "node:test";
import assert from "node:assert/strict";
import { alonePoints, chartLayout, fitLabel, labelEvery, linePath, nearestPoint, niceStep, valueTicks } from "../js/ui/chart-layout.js";
import { decimalCmp, decimalDiff } from "../js/kinds/common.js";

test("steps are round", () => {
  assert.equal(niceStep(100, 4), 50);
  assert.equal(niceStep(7, 4), 2);
  assert.equal(niceStep(0.3, 3), 0.1);
  assert.equal(niceStep(0, 4), 1);
});

test("ticks start at zero and cover goals", () => {
  const a = valueTicks([3, 12, null, 7, 60]);
  assert.equal(a.lo, 0);
  assert.ok(a.hi >= 60);
  assert.deepEqual(a.ticks, [0, 20, 40, 60]);
  const neg = valueTicks([-5, 8]);
  assert.ok(neg.lo <= -5 && neg.ticks.includes(0));
  assert.deepEqual(valueTicks([0.1, 0.2]).ticks, [0, 0.05, 0.1, 0.15, 0.2]);
  assert.deepEqual(valueTicks([]).ticks, [0, 0.5, 1]);
});

test("labels thin out to fit", () => {
  assert.equal(labelEvery(12, 800), 1);
  assert.equal(labelEvery(30, 300), 8);
  assert.equal(labelEvery(1, 10), 1);
});

test("a missing value breaks the line", () => {
  const d = linePath([1, null, 3, 4], (i) => i * 10, (v) => 100 - v);
  assert.equal(d, "M0,99M20,97L30,96");
});

test("bars of several series sit side by side from the base", () => {
  const lay = chartLayout({ series: [[1, 2], [3, null]], width: 400, height: 200, bar: true });
  const [a, b] = lay.marks.map((m) => m.bars);
  assert.equal(b[1], null);
  assert.ok(a[0].x < b[0].x);
  const base = lay.ticks.find((t) => t.v === 0).y;
  assert.ok(Math.abs(a[0].y + a[0].h - base) < 0.2);
});

test("the pointer finds the nearest point", () => {
  const lay = chartLayout({ series: [[1, 2, 3, 4, 5]], width: 468, height: 200 });
  assert.equal(nearestPoint(lay.x(3) + 5, 5, lay), 3);
  assert.equal(nearestPoint(0, 5, lay), 0);
  assert.equal(nearestPoint(10_000, 5, lay), 4);
});

test("a thousand points lay out fast", () => {
  const values = Array.from({ length: 1000 }, (_, i) => Math.sin(i / 20) * 100);
  const start = performance.now();
  const lay = chartLayout({ series: [values, values.map((v) => v / 2)], lines: [50], width: 900, height: 200 });
  assert.ok(performance.now() - start < 30);
  assert.equal(lay.marks[0].path.split("L").length, 1000);
});

test("differences are exact", () => {
  assert.equal(decimalDiff("1500.50", "0.70", 2), "1499.80");
  assert.equal(decimalDiff("3", "12", 0), "-9");
  assert.equal(decimalDiff("0.1", "0.3", 2), "-0.20");
  assert.equal(decimalCmp("-0.20", "0", 2), -1);
  assert.equal(decimalCmp("90071992547409930.01", "90071992547409930.00", 2), 1);
});

test("a point with no neighbours gets a dot", () => {
  const x = (i) => i * 10;
  const y = (v) => 100 - v;
  assert.deepEqual(alonePoints([null, 5, null, 3, 4, null, 7], x, y), [
    { x: 10, y: 95 },
    { x: 60, y: 93 },
  ]);
  assert.deepEqual(alonePoints([], x, y), []);
});

test("stacked bars sit one on another and the axis holds their totals", async () => {
  const { chartLayout, stackTotals } = await import("../js/ui/chart-layout.js");
  const series = [
    [1, 2, null],
    [3, 0, 4],
  ];
  assert.deepEqual(stackTotals(series), [4, 2, 4]);
  const lay = chartLayout({ series, width: 400, height: 200, stacked: true });
  const [low, high] = lay.marks.map((m) => m.bars);
  // The second sits on the first: its bottom is the first's top.
  assert.equal(Math.round(high[0].y + high[0].h), Math.round(low[0].y));
  assert.equal(high[1], null, "zero is no bar");
  assert.equal(low[2], null);
  assert.equal(low[0].x, high[0].x, "one column per point");
  assert.ok(lay.ticks.at(-1).v >= 4);
});

test("long option labels are cut to their room", () => {
  assert.equal(fitLabel("Reading", 100), "Reading");
  assert.equal(fitLabel("Практическая грамматика", 65), "Практичес…");
  assert.equal(fitLabel("", 10), "");
  assert.equal(fitLabel("Abc", 1), "A…");
});
