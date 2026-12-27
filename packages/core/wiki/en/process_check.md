# Step checks

What the server checks before a step of a process. If a check fails, the step is not taken and the person sees what is missing.

- **`needs`** — fields that must be filled: `needs = ["title", "amount"]`.
- **`when`** — conditions on the record's values, as in filters: `{ field = "amount", op = "lte", value = "50000" }`. All of them must hold (see "Condition").
- **`comment`** — a comment on the step:
  - `none` (the default) — no comment;
  - `optional` — one may be written;
  - `required` — the step cannot be taken without one, for a rejection say.

The comment goes into the record's journal with the step. The right to the step is always checked first.
