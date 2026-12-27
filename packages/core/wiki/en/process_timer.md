# Timer

A step of a process the server takes by itself once a record has stayed in a state long enough: "cancel a draft after 30 days".

`after = "30d"` — a number and a unit: `m` minutes, `h` hours, `d` days. From 1 minute to 366 days.

- Time counts from the moment the record entered the `from` state. If the record leaves it earlier, the timer is dropped.
- A timed step has one state in `from` and no comment: no person takes it.
- `needs` and `when` hold here too: if they fail, the step is not taken.
- The step is taken on behalf of whoever attached the process to the table and is journaled so. No separate right to the step is needed for it.
