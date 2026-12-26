import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compare, matches, plan, run, scaled } from "../js/offline/local-query.js";

const cases = JSON.parse(readFileSync(new URL("./query-cases.json", import.meta.url)));

for (const c of cases.cases) {
  test(`as on the server: ${c.name}`, () => {
    const p = plan(c.params, cases.fields, null, cases.today);
    assert.ok(p, "the plan is understood");
    assert.deepEqual(run(p, cases.records).map((r) => r.id), c.expect);
  });
}

test("decimals are scaled exactly, like the server's parse_decimal", () => {
  assert.equal(scaled("12.5", 2), 1250n);
  assert.equal(scaled("-0.001", 3), -1n);
  assert.equal(scaled("1.234", 2), null, "too many digits");
  assert.equal(scaled("1.", 2), null);
  assert.equal(scaled("99999999999999999.99", 2), 9999999999999999999n);
});

test("text is in code point order", () => {
  assert.ok(compare("～", "😀") < 0, "U+FF5E before U+1F600, unlike UTF-16 order");
  assert.ok(compare("a", "ab") < 0);
  assert.ok(compare("Z", "a") < 0);
  assert.equal(compare("ё", "ё"), 0);
});

test("deleted records never match; unknown parameters are not guessed", () => {
  const p = plan([], cases.fields);
  assert.equal(matches(p, { id: "x", deleted_at: "2026-01-01T00:00:00.000Z", fields: {} }), false);
  assert.equal(plan([["f.nope", "eq:1"]], cases.fields), null);
  assert.equal(plan([["f.n", "eq:x"]], cases.fields), null);
  assert.equal(plan([["cursor", "abc"]], cases.fields), null);
});
