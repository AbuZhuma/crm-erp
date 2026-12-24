import { test } from "node:test";
import assert from "node:assert/strict";
import * as f from "../js/core/format.js";

test("decimals stay exact strings", () => {
  assert.deepEqual(f.parseDecimal("1 234,5", 2), { value: "1234.50" });
  assert.deepEqual(f.parseDecimal("-0,00", 2), { value: "0.00" });
  assert.deepEqual(f.parseDecimal("007", 0), { value: "7" });
  assert.deepEqual(f.parseDecimal("1.234", 2), { error: "v_scale", params: { n: 2 } });
  assert.deepEqual(f.parseDecimal("12a", 2), { error: "v_number" });
  assert.deepEqual(f.parseDecimal("", 2), { value: null });
  assert.deepEqual(f.parseDecimal("90071992547409931.99", 2), { value: "90071992547409931.99" });
  // What we show must read back: "," groups thousands in English, is the point in Russian.
  assert.deepEqual(f.parseDecimal(f.formatDecimal("473369.28", "en"), 2, "en"), { value: "473369.28" });
  assert.deepEqual(f.parseDecimal(f.formatDecimal("-473369.28", "ru"), 2, "ru"), { value: "-473369.28" });
  assert.deepEqual(f.parseDecimal("12,5", 2, "ru"), { value: "12.50" });
  assert.deepEqual(f.parseDecimal("12.5", 2, "ru"), { value: "12.50" });
  assert.deepEqual(f.parseInteger("12,000", "en"), { value: 12000 });
  assert.equal(f.formatDecimal("-1234567.50", "en"), "-1,234,567.50");
  assert.match(f.formatDecimal("1234.50", "ru"), /^1\s234,50$/);
  assert.equal(f.compareDecimal("10.00", "9.50"), 1);
  assert.equal(f.compareDecimal("-1.00", "-1.00"), 0);
});

test("integers", () => {
  assert.deepEqual(f.parseInteger(" 12 000 "), { value: 12000 });
  assert.deepEqual(f.parseInteger("1.5"), { error: "v_integer" });
  assert.deepEqual(f.parseInteger("99999999999999999999"), { error: "v_integer" });
});

test("dates in both orders", () => {
  const today = new Date(2026, 11, 18);
  assert.deepEqual(f.parseDate("17.12.2026", "ru"), { value: "2026-12-17" });
  assert.deepEqual(f.parseDate("1.2.26", "ru"), { value: "2026-02-01" });
  assert.deepEqual(f.parseDate("5.3", "ru", today), { value: "2026-03-05" });
  assert.deepEqual(f.parseDate("12/17/2026", "en"), { value: "2026-12-17" });
  assert.deepEqual(f.parseDate("2026-02-29", "ru"), { error: "v_date" });
  assert.deepEqual(f.parseDate("2028-02-29", "ru"), { value: "2028-02-29" });
  assert.equal(f.formatDate("2026-12-17", "ru"), "17.12.2026");
  assert.equal(f.formatDate("2026-12-17", "en"), "12/17/2026");
});

test("date-times go through the user's time zone", () => {
  assert.equal(f.formatDateTime("2026-12-17T03:00:00.000Z", "ru", "Asia/Bishkek"), "17.12.2026 09:00");
  assert.equal(f.toIsoDateTime("2026-12-17", { h: 9, mi: 0 }, "Asia/Bishkek"), "2026-12-17T03:00:00.000Z");
  // Across a daylight saving change: Berlin is UTC+2 in summer, UTC+1 in winter.
  assert.equal(f.toIsoDateTime("2026-07-01", { h: 12, mi: 0 }, "Europe/Berlin"), "2026-07-01T10:00:00.000Z");
  assert.equal(f.toIsoDateTime("2026-01-01", { h: 12, mi: 0 }, "Europe/Berlin"), "2026-01-01T11:00:00.000Z");
  assert.deepEqual(f.parseTime("905"), { h: 9, mi: 5 });
  assert.deepEqual(f.parseTime("24:00"), { error: "v_time" });
});

test("durations", () => {
  const units = { d: "d", h: "h", m: "min", s: "s" };
  assert.equal(f.formatDuration(5400, units), "1 h 30 min");
  assert.equal(f.formatDuration(90061, units), "1 d 1 h 1 min 1 s");
  assert.deepEqual(f.parseDuration("1:30"), { value: 5400 });
  assert.deepEqual(f.parseDuration("90"), { value: 5400 });
  assert.deepEqual(f.parseDuration("1ч 30м"), { value: 5400 });
  assert.deepEqual(f.parseDuration("2d 3h"), { value: 183600 });
  assert.deepEqual(f.parseDuration("1:75"), { error: "v_duration" });
  assert.deepEqual(f.parseDuration("abc"), { error: "v_duration" });
});

test("money", () => {
  assert.equal(f.formatMoney({ amount: "10.50", currency: "KGS" }, "en"), "10.50 KGS");
});

test("currencies are offered frequent first, with their names", async () => {
  const { currencyOptions } = await import("../js/fields/money.js");
  const list = currencyOptions(["AED", "USD", "KGS", "EUR"], "ru", true);
  assert.deepEqual(list.map((o) => o.id), ["KGS", "USD", "EUR", "AED"]);
  assert.match(list[0].label, /^KGS — /);
  const short = currencyOptions(["KGS"], "en");
  assert.equal(short[0].label, "KGS");
  assert.match(short[0].hint, /som/i);
});
