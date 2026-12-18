import { test } from "node:test";
import assert from "node:assert/strict";
import { match } from "../js/core/router.js";

test("routes match whole paths with parameters", () => {
  const routes = [
    ["/w/:ws", "home"],
    ["/w/:ws/s/:section", "section"],
    ["/w/:ws/trash", "trash"],
  ];
  assert.deepEqual(match(routes, "/w/a1/s/b%202"), { handler: "section", params: { ws: "a1", section: "b 2" } });
  assert.deepEqual(match(routes, "/w/a1/"), { handler: "home", params: { ws: "a1" } });
  assert.equal(match(routes, "/w/a1/trash").handler, "trash");
  assert.equal(match(routes, "/w/a1/s"), null);
  assert.equal(match(routes, "/w/a1/s/x/y"), null);
});
