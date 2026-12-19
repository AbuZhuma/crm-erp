import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { parse, text, occurs } from "../js/core/repeat.js";

const cases = JSON.parse(readFileSync(new URL("./repeat-cases.json", import.meta.url)));

test("bad rules are refused, as on the server", () => {
  for (const bad of cases.invalid) assert.equal(parse(bad), null, bad);
});

test("rules are written one way and fall on the same days as on the server", () => {
  for (const c of cases.cases) {
    const r = parse(c.rule);
    assert.ok(r, c.rule);
    assert.equal(text(r), c.text, c.rule);
    assert.deepEqual(parse(text(r)), r, `${c.rule}: text parses back`);
    for (const d of c.yes) assert.ok(occurs(r, d), `${c.rule} on ${d}`);
    for (const d of c.no) assert.ok(!occurs(r, d), `${c.rule} not on ${d}`);
  }
});
