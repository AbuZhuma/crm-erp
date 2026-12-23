import { test } from "node:test";
import assert from "node:assert/strict";
import { edgeSpeed, flowIndex, flowMark, listIndex, moveItem, snapSpan, treeZone, wrapIndex } from "../js/ui/drag-geometry.js";

const rect = (left, top, width, height) => ({ left, top, right: left + width, bottom: top + height });

test("a tree row: before, into, after", () => {
  const r = rect(0, 100, 200, 40);
  assert.equal(treeZone(r, 101), "before");
  assert.equal(treeZone(r, 109), "before");
  assert.equal(treeZone(r, 120), "inside");
  assert.equal(treeZone(r, 131), "after");
  assert.equal(treeZone(r, 139), "after");
  // Where going in is not allowed, the halves.
  assert.equal(treeZone(r, 119, false), "before");
  assert.equal(treeZone(r, 121, false), "after");
});

test("a column of items: the place splits each item in halves", () => {
  const rows = [rect(0, 0, 100, 20), rect(0, 20, 100, 20), rect(0, 40, 100, 20)];
  assert.equal(listIndex(rows, -5), 0);
  assert.equal(listIndex(rows, 9), 0);
  assert.equal(listIndex(rows, 11), 1);
  assert.equal(listIndex(rows, 45), 2);
  assert.equal(listIndex(rows, 55), 3);
  assert.equal(listIndex([], 10), 0);
});

test("tabs on two lines: by the line, then by the middle of each tab", () => {
  const tabs = [rect(0, 0, 80, 30), rect(80, 0, 120, 30), rect(0, 30, 90, 30)];
  assert.equal(wrapIndex(tabs, 10, 15), 0);
  assert.equal(wrapIndex(tabs, 50, 15), 1);
  assert.equal(wrapIndex(tabs, 190, 15), 2);
  assert.equal(wrapIndex(tabs, 20, 45), 2);
  assert.equal(wrapIndex(tabs, 80, 45), 3);
});

// A grid of four 100 px columns with 10 px gaps: [1][1][2] / [4] / [1]
const grid = [
  rect(0, 0, 100, 80),
  rect(110, 0, 100, 80),
  rect(220, 0, 210, 80),
  rect(0, 90, 430, 200),
  rect(0, 300, 100, 80),
];

test("blocks in a grid: in a line, by the middles", () => {
  assert.equal(flowIndex(grid, 20, 40), 0);
  assert.equal(flowIndex(grid, 80, 40), 1);
  assert.equal(flowIndex(grid, 200, 40), 2);
  assert.equal(flowIndex(grid, 400, 40), 3);
});

test("a wide block alone in its line splits by height", () => {
  assert.equal(flowIndex(grid, 300, 120), 3);
  assert.equal(flowIndex(grid, 20, 260), 4);
});

test("beside a narrow block alone, the free space is after it", () => {
  assert.equal(flowIndex(grid, 300, 310), 5);
  assert.equal(flowIndex(grid, 50, 310), 4);
  assert.equal(flowIndex(grid, 50, 370), 5);
});

test("between lines and beyond them, the nearest line decides", () => {
  assert.equal(flowIndex(grid, 20, -50), 0);
  assert.equal(flowIndex(grid, 300, 600), 5);
  assert.equal(flowIndex([], 10, 10), 0);
});

test("a pulled width snaps to whole columns", () => {
  assert.equal(snapSpan(100, 100, 10), 1);
  assert.equal(snapSpan(150, 100, 10), 1);
  assert.equal(snapSpan(170, 100, 10), 2);
  assert.equal(snapSpan(320, 100, 10), 3);
  assert.equal(snapSpan(900, 100, 10), 4);
  assert.equal(snapSpan(10, 100, 10), 1);
});

test("scrolling starts near an edge and speeds up towards it", () => {
  assert.equal(edgeSpeed(300, 0, 600), 0);
  assert.ok(edgeSpeed(30, 0, 600) < 0);
  assert.ok(edgeSpeed(5, 0, 600) < edgeSpeed(30, 0, 600));
  assert.ok(edgeSpeed(590, 0, 600) > 0);
  assert.equal(edgeSpeed(-20, 0, 600), -18);
  // A box too small to scroll in by its edges.
  assert.equal(edgeSpeed(5, 0, 100), 0);
});

test("moving an item to a place", () => {
  const abc = ["a", "b", "c", "d"];
  assert.deepEqual(moveItem(abc, 0, 2), ["b", "a", "c", "d"]);
  assert.deepEqual(moveItem(abc, 0, 4), ["b", "c", "d", "a"]);
  assert.deepEqual(moveItem(abc, 3, 0), ["d", "a", "b", "c"]);
  assert.deepEqual(moveItem(abc, 2, 1), ["a", "c", "b", "d"]);
  // Its own place, before or after itself: nothing moves.
  assert.deepEqual(moveItem(abc, 1, 1), abc);
  assert.deepEqual(moveItem(abc, 1, 2), abc);
});

test("the insertion mark: in the gap before a block, across a wide one", () => {
  // Before the second narrow block: a vertical line in the gap between the two.
  assert.deepEqual(flowMark(grid, 1, 430, 10), { x: 103.5, y: 0, w: 3, h: 80 });
  // Before the wide block: a line across it, in the gap above.
  assert.deepEqual(flowMark(grid, 3, 430, 10), { x: 0, y: 83.5, w: 430, h: 3 });
  // The end, after a narrow block: to its right.
  assert.deepEqual(flowMark(grid, 5, 430, 10), { x: 103.5, y: 300, w: 3, h: 80 });
  // The end after a wide block: under it.
  assert.deepEqual(flowMark(grid.slice(0, 4), 4, 430, 10), { x: 0, y: 293.5, w: 430, h: 3 });
  assert.equal(flowMark([], 0, 430, 10), null);
});
