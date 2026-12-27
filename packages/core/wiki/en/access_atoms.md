# Permission atoms

The smallest rights roles are made of. A role is a set of atoms; it is given to a member on the whole workspace or on one object: a section, a table, a field. Each atom has a narrowest object it can be given on: "read records" down to a table, "read a field" down to a field.

The server checks rights on every action, the same for the interface and the API. A right given on the workspace holds in all its sections; one given on a section, in all its tables.

Besides the atoms listed on the right there are atoms of processes and buttons:

- `process.<process>.<step>`, `process.<process>.*`, `process.*` — steps of processes (see "Step");
- `action.<button>`, `action.*` — buttons (see "Button").

Why a person has a right or not is shown by "Why is there access" in "People".
