# Session

Interface: time spent on a task. Fields `task` (a reference to the task, optional), `start` and `end`, `duration` (seconds) and `note`. The stopwatch in the top bar writes a session when it is stopped, or a person adds one by hand. Time is counted only in sessions, a report of the day has none, so it is never counted twice. Fields that both the task and the session have (same ID and type) are copied from the task, such as the direction.
