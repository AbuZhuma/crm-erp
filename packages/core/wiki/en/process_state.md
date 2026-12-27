# State

The stage a record of a process is at: "draft", "in review", "paid". The state is kept in a choice field of the record itself (`field`), so lists, filters, cards, offline copies and real time treat it like any field. A new record starts in `initial`.

A state has two settings:

- **`edit` — what may be changed by hand** while the record is in this state:
  - `true` (the default) — every field;
  - `false` — nothing, the record is read-only;
  - a list of field codes — only those.
  The state field itself is never changed by hand, only by a step.
- **`final = true` — a final state.** No steps leave it; the process is over for the record.

Every step between states goes into the journal: who, when, from where, to where, with what comment.
