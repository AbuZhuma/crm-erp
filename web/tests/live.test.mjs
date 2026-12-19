import { test } from "node:test";
import assert from "node:assert/strict";
import { backoff, continues } from "../js/core/live.js";
import { sort } from "../js/core/apply.js";

test("a run must start right after the last number", () => {
  assert.equal(continues(10, { from: 11, to: 11 }), true);
  assert.equal(continues(10, { from: 11, to: 15 }), true);
  assert.equal(continues(10, { from: 12, to: 15 }), false, "a gap");
  assert.equal(continues(10, { from: 9, to: 10 }), false, "late, already had");
});

test("retries wait longer, up to 30 seconds", () => {
  assert.deepEqual([0, 1, 2, 3, 4, 5, 9].map(backoff), [1000, 2000, 5000, 10000, 30000, 30000, 30000]);
});

const rec = (id, rev) => ({ id, collection_id: "c1", revision: rev, fields: {} });

test("records come once each, with what happened first", () => {
  const msg = {
    from: 1,
    to: 3,
    items: [
      { entity: "record", entity_id: "r1", op: "create", actor: "m2" },
      { entity: "record", entity_id: "r1", op: "update", actor: "m2" },
      { entity: "record", entity_id: "r2", op: "delete", actor: "m3" },
      // Hidden from this person since: no row was sent.
      { entity: "record", entity_id: "r3", op: "update", actor: "m3" },
    ],
    records: { r1: rec("r1", 2), r2: { ...rec("r2", 5), deleted_at: "2026-12-19T10:00:00Z" } },
    lost: ["r9"],
  };
  const out = sort(msg);
  assert.deepEqual(
    out.records.map((r) => [r.row.id, r.info.op, r.info.actor, r.info.live]),
    [
      ["r1", "create", "m2", true],
      ["r2", "delete", "m3", true],
    ],
  );
  assert.deepEqual(out.lost, ["r9"]);
  assert.equal(out.sections || out.collections || out.members, false);
});

test("structure is read again once per kind", () => {
  const msg = {
    from: 1,
    to: 9,
    items: [
      { entity: "section", entity_id: "s1", op: "update" },
      { entity: "section", entity_id: "s2", op: "update" },
      { entity: "collection", entity_id: "c1", collection_id: "c1", op: "field_add" },
      { entity: "page", entity_id: "p1", op: "update" },
      { entity: "page", entity_id: "p9", op: "create" },
      { entity: "form", entity_id: "f1", collection_id: "c1", op: "update" },
      { entity: "grant", entity_id: "g1", op: "create" },
      { entity: "workspace", entity_id: "w1", op: "update" },
    ],
    records: {},
  };
  const out = sort(msg, (id) => (id === "p1" ? "s1" : null));
  assert.equal(out.sections, true);
  assert.equal(out.collections, true);
  assert.equal(out.members, true);
  assert.equal(out.workspace, true);
  assert.deepEqual([...out.pages], ["s1"]);
  assert.deepEqual([...out.pageIds], ["p9"]);
  assert.deepEqual([...out.forms], ["c1"]);
});

test("a lock of ours is let go after 5 minutes without input", async () => {
  const { idle, IDLE_MS } = await import("../js/core/locks.js");
  assert.equal(idle(0, IDLE_MS - 1), false);
  assert.equal(idle(0, IDLE_MS), true);
});
