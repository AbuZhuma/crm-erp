// The stopwatch's face and time as analytics shows it (docs/027).

import { test } from "node:test";
import assert from "node:assert/strict";
import { clockText } from "../js/core/clock.js";
import { use } from "../js/core/i18n.js";
import { hoursText, plotted } from "../js/kinds/common.js";

test("the face counts hours past a day", () => {
  assert.equal(clockText(0), "00:00:00");
  assert.equal(clockText(42 * 60 + 15.9), "00:42:15");
  assert.equal(clockText(26 * 3600 + 61), "26:01:01");
  assert.equal(clockText(-5), "00:00:00", "a clock behind the server never shows less than nothing");
});

test("time spent reads in hours and minutes", () => {
  use("ru", { dur_h: "ч", dur_m: "м" });
  assert.equal(hoursText(0), "0 м");
  assert.equal(hoursText(29), "0 м");
  assert.equal(hoursText(45 * 60 + 30), "46 м");
  assert.equal(hoursText(12 * 3600 + 40 * 60), "12 ч 40 м");
  assert.equal(hoursText(30 * 3600), "30 ч", "hours, never days");
  assert.equal(hoursText(-5400), "−1 ч 30 м");
  assert.equal(plotted("5400", { unit: "duration" }), 1.5);
  assert.equal(plotted("7", { unit: "count" }), 7);
});
