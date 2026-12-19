import { test } from "node:test";
import assert from "node:assert/strict";
import { outcome, sendable } from "../js/offline/outbox.js";
import { kept, newer } from "../js/offline/copies.js";

test("each answer settles a queued change one way", () => {
  assert.equal(outcome(200), "done");
  assert.equal(outcome(201), "done");
  assert.equal(outcome(0, "network"), "retry", "no connection");
  assert.equal(outcome(503), "retry");
  assert.equal(outcome(429, "rate_limited"), "retry");
  assert.equal(outcome(401, "unauthorized"), "retry", "signed out: waits for the same person");
  assert.equal(outcome(409, "revision_conflict"), "conflict");
  assert.equal(outcome(409, "id_taken"), "rejected");
  assert.equal(outcome(423, "locked"), "locked");
  assert.equal(outcome(403, "forbidden"), "rejected");
  assert.equal(outcome(404, "not_found"), "rejected");
  assert.equal(outcome(422, "required"), "rejected");
});

test("changes go in order; a record waits behind its own unsettled change", () => {
  const q = (n, record_id, state = "queued") => ({ n, record_id, state });
  const items = [q(1, "a", "conflict"), q(2, "b"), q(3, "a"), q(4, "c", "locked"), q(5, "c"), q(6, "b")];
  assert.deepEqual(sendable(items).map((i) => i.n), [2, 6]);
  assert.deepEqual(sendable([]), []);
});

test("copies keep tables for 30 days and own unsent changes win", () => {
  const day = 86_400_000;
  assert.equal(kept(0, 29 * day), true);
  assert.equal(kept(0, 30 * day), false);
  assert.equal(newer(null, { revision: 1 }), true);
  assert.equal(newer({ revision: 2 }, { revision: 3 }), true);
  assert.equal(newer({ revision: 3 }, { revision: 3 }), true, "the same revision again is harmless");
  assert.equal(newer({ revision: 4 }, { revision: 3 }), false, "an older copy never wins");
  assert.equal(newer({ revision: 1, pending: true }, { revision: 5 }), false, "own unsent change stays");
});
