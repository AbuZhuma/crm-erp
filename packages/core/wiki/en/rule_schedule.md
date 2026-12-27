# Schedule

A rule that runs by time rather than on an event: "every weekday at 09:00".

| Key | Meaning |
|---|---|
| `every` | `day` every day, `weekday` on weekdays, `week` on days of the week, `month` once a month |
| `at` | The time, `"09:00"` |
| `days` | For `week`: the days, `["mon", "thu"]` |
| `day` | For `month`: 1 to 31. In a shorter month — its last day |
| `interval` | Every how many days, weeks or months: 1 to 12. Not for `weekday` |

Time is in the rule's time zone, set when it is turned on. The interval counts from the day it was turned on. A missed run (the server was down) is not made up for: the next one comes on schedule.
