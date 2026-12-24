# Goal

The interface of a metric's goal: "10 hours of ORT a week", "6 mocks a month", "ORT score 235". A table of such records may be in any section of the workspace: widgets find goals themselves.

| Field | Type | Meaning |
|---|---|---|
| `metric` | choice | The metric. Option IDs are names of metrics of the schema's own package: `time_total` in `study.goal` is `study.time_total` |
| `value` | decimal | How much. A goal of time is in hours |
| `period` | choice | For what period: `day`, `week`, `month`, `quarter`, `year`. Empty: a value that does not add up (a score) |

How a goal is shown:

- **on a chart**: a dashed "Goal" line;
- **in a number**: as a share, "62 % of the goal".

A goal is scaled to the period shown. A weekly goal of 10 hours on a daily chart is 1 h 26 min a day, over 31 days 44 h 17 min. Over a whole week, month, quarter or year of its own period it is the goal itself. A score is never scaled. When a metric has several goals, the one changed last counts.
