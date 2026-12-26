import { test } from "node:test";
import assert from "node:assert/strict";
import { fold, matchesWords } from "../js/core/text-match.js";

test("fold: lower case, «ё» as «е», single spaces", () => {
  assert.equal(fold("  Ёлка   ДА\tнет "), "елка да нет");
  assert.equal(fold(undefined), "");
});

test("every word of the query is in the text, in any order", () => {
  const line = "Деньги core.money";
  assert.ok(matchesWords(line, "деньги"));
  assert.ok(matchesWords(line, "core.money"));
  assert.ok(matchesWords(line, "money ДЕН"));
  assert.ok(!matchesWords(line, "деньги валюта"));
  assert.ok(matchesWords("Отчёт по счёту", "отчет"));
});

test("an empty query matches everything", () => {
  assert.ok(matchesWords("Текст core.text", ""));
  assert.ok(matchesWords("Текст core.text", "   "));
});
