# Condition

A check of a field's value: `{ field = "status", op = "eq", value = "approved" }`. Conditions are used by filters of views and metrics, by rule events (`where`), by step checks (`when`) and by buttons (`where`). Several conditions must all hold.

| Operation | Meaning |
|---|---|
| `eq`, `ne` | Equal, not equal |
| `lt`, `lte`, `gt`, `gte` | Less, at most, greater, at least |
| `contains` | Text contains; for a multiple choice — has the option |
| `empty`, `notempty` | Empty, filled. No value |

Which operations a field takes is up to its type. The list on the right comes from the code: each operation names the field types that understand it. A value is written the way the field accepts it: a date `2026-12-27`, money `1500.00`, a choice by its option's code.
