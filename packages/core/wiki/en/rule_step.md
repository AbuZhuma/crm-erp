# Steps

What a rule or a button does: the list of steps `do`, in order. All steps of one run are written together or not at all.

| Step | What it does |
|---|---|
| `create = "<target>"` | Creates a record in the target's table, `fields` are its fields |
| `update = "@record"` | Changes a record, `fields` are the new values |
| `transition = { process, id }` | Takes a step of a process on a record, `comment` is its comment |

**Which record** (`update`, `record` of `transition`):

- `@record` — the one that set the rule off;
- `@record.<field>` — the one a reference field points to;
- `@input.<field>` — the one picked in the button's dialog;
- `@created.<number>` — the one an earlier step created, counting from 1.

**Targets** (`targets`) are the tables a rule works with. Each says what it needs (a schema or an interface); when the rule is turned on, a fitting table of the workspace is bound to it. Field values — see "Values".

Steps run on behalf of whoever turned the rule on or pressed the button, with their rights.
