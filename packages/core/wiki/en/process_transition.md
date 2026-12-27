# Step

A step of a process from some states to another: "Submit for review", "Approve". A record shows it as a button while the record is in one of the `from` states.

| Key | Meaning |
|---|---|
| `id` | The step's code in the process |
| `title` | The button's name, in Russian and English |
| `from` | States the step can be taken from |
| `to` | The state after the step |
| `set` | Fields the step fills by itself, like `approved_on = "@today"`. Values as in rules (see "Values") |
| `needs`, `when`, `comment` | Checks before the step (see "Step checks") |
| `after` | The step is taken by itself on a timer (see "Timer") |

**The right to a step** is the atom `process.<process>.<step>`. `process.<process>.*` gives every step of the process, `process.*` every step of every process. Atoms are given in roles like other permissions.

A step is one command: the checks, the new state and the fields of `set` are written together or not at all.
