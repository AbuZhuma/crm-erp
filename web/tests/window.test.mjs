import { test } from "node:test";
import assert from "node:assert/strict";
import { visibleRange, nearEnd, scrollFor } from "../js/ui/table/window.js";

test("only the rows in view and a margin are drawn", () => {
  const r = visibleRange({ scrollTop: 32_000, viewport: 640, rowHeight: 32, total: 10_000, overscan: 5 });
  assert.deepEqual(r, { start: 995, end: 1026, top: 995 * 32 });
  assert.deepEqual(visibleRange({ scrollTop: 0, viewport: 640, rowHeight: 32, total: 3 }), { start: 0, end: 3, top: 0 });
  assert.deepEqual(visibleRange({ scrollTop: 0, viewport: 640, rowHeight: 32, total: 0 }), { start: 0, end: 0, top: 0 });
  // Scrolled past the end (rows were removed): still draws the last ones.
  const past = visibleRange({ scrollTop: 99_999, viewport: 640, rowHeight: 32, total: 10, overscan: 2 });
  assert.equal(past.end, 10);
  assert.ok(past.start <= 9);
});

test("the next page loads before the end is reached", () => {
  assert.equal(nearEnd({ scrollTop: 0, viewport: 600, rowHeight: 30, total: 100 }), false);
  assert.equal(nearEnd({ scrollTop: 2000, viewport: 600, rowHeight: 30, total: 100 }), true);
});

test("keyboard moves scroll just enough", () => {
  assert.equal(scrollFor({ index: 5, scrollTop: 0, viewport: 300, rowHeight: 30 }), null);
  assert.equal(scrollFor({ index: 12, scrollTop: 0, viewport: 300, rowHeight: 30, header: 30 }), 120);
  assert.equal(scrollFor({ index: 2, scrollTop: 200, viewport: 300, rowHeight: 30 }), 60);
});
