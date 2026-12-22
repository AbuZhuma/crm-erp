import { test } from "node:test";
import assert from "node:assert/strict";
import { addDays, daysBetween } from "../js/kinds/today-data.js";

test("days move across months, years and a leap day", () => {
  assert.equal(addDays("2026-12-31", 1), "2027-01-01");
  assert.equal(addDays("2028-03-01", -1), "2028-02-29");
  assert.equal(addDays("2026-03-29", 1), "2026-03-30");
  assert.equal(daysBetween("2026-12-22", "2027-02-20"), 60);
  assert.equal(daysBetween("2026-12-22", "2026-12-20"), -2);
});
