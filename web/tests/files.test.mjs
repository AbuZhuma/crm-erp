import { test } from "node:test";
import assert from "node:assert/strict";
import { acceptOf } from "../js/fields/file-editor.js";
import { formatSize } from "../js/fields/file.js";

test("a file field offers the picker only the types it accepts", () => {
  assert.equal(acceptOf({}), "application/pdf,image/png,image/jpeg,image/webp");
  assert.equal(acceptOf({ accept: ["pdf"] }), "application/pdf");
  assert.equal(acceptOf({ accept: ["image", "png"] }), "image/png,image/jpeg,image/webp");
});

test("a size reads in bytes, kilobytes or megabytes", () => {
  assert.match(formatSize(512, "en"), /^512 /);
  assert.match(formatSize(182 * 1024, "en"), /^182 /);
  assert.match(formatSize(1.25 * 1024 * 1024, "en"), /^1\.3 /);
  assert.match(formatSize(1.25 * 1024 * 1024, "ru"), /^1,3 /);
});
