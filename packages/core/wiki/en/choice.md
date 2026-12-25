# Choice

One option from the `options` list: `{ id = "high", title = { ru = "Высокий", en = "High" } }`. The option ID is stored.

With `open = true` a person may add a value of their own right in the form, with no change to package files: it is stored as written (up to 100 characters on one line) and offered next time along with the options, so the list grows by itself. `options` may then be left out.

An option with `closed = true` closes a deadline: when the field is `state` and the schema gives a deadline (`today.deadline`), the deadline no longer shows in «Today» in this state. This way states close deadlines without a process.
