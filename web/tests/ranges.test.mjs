import { test } from "node:test";
import assert from "node:assert/strict";
import { dayIn, presetRange, rangeDays, rangeParams } from "../js/core/ranges.js";
import { calendarRange } from "../js/kinds/calendar.js";

test("presets are whole calendar periods or the last days", () => {
  // 24.12.2026 is a Thursday.
  const today = "2026-12-24";
  assert.deepEqual(presetRange("today", today), { from: today, to: today });
  assert.deepEqual(presetRange("d7", today), { from: "2026-12-18", to: today });
  assert.deepEqual(presetRange("d30", today), { from: "2026-11-25", to: today });
  assert.deepEqual(presetRange("week", today), { from: "2026-12-21", to: "2026-12-27" });
  assert.deepEqual(presetRange("month", today), { from: "2026-12-01", to: "2026-12-31" });
  assert.deepEqual(presetRange("quarter", today), { from: "2026-10-01", to: "2026-12-31" });
  assert.deepEqual(presetRange("year", today), { from: "2026-01-01", to: "2026-12-31" });
  assert.deepEqual(presetRange("all", today), { all: true, to: today });
  assert.equal(presetRange("default", today), null);
});

test("weeks and months across a year and a leap February", () => {
  assert.deepEqual(presetRange("week", "2027-01-01"), { from: "2026-12-28", to: "2027-01-03" });
  assert.deepEqual(presetRange("month", "2028-02-10"), { from: "2028-02-01", to: "2028-02-29" });
  assert.deepEqual(presetRange("quarter", "2027-03-31"), { from: "2027-01-01", to: "2027-03-31" });
  assert.deepEqual(presetRange("week", "2026-12-27"), { from: "2026-12-21", to: "2026-12-27" }, "Sunday ends its week");
});

test("parameters, lengths and the member's day", () => {
  assert.deepEqual(rangeParams({ from: "2026-12-01", to: "2026-12-31" }), [["from", "2026-12-01"], ["to", "2026-12-31"]]);
  assert.deepEqual(rangeParams({ all: true, to: "2026-12-24" }), [["range", "all"]]);
  assert.deepEqual(rangeParams(null), []);
  assert.equal(rangeDays({ from: "2026-12-01", to: "2026-12-31" }), 31);
  // 20:30 UTC on the 18th is already the 19th in Bishkek.
  const at = new Date(Date.UTC(2026, 11, 18, 20, 30));
  assert.equal(dayIn("UTC", at), "2026-12-18");
  assert.equal(dayIn("Asia/Bishkek", at), "2026-12-19");
});

test("the calendar asks a year and a week at most", () => {
  assert.deepEqual(calendarRange(null, "2026-12-24"), { from: "2025-12-19", to: "2026-12-24" });
  assert.deepEqual(calendarRange({ from: "2026-12-01", to: "2026-12-31" }, "2026-12-24"), { from: "2026-12-01", to: "2026-12-31" });
  assert.deepEqual(calendarRange({ all: true, to: "2026-12-24" }, "2026-12-24"), { from: "2025-12-19", to: "2026-12-24" });
});
