# Plan and fact

A widget kind of the «Today» package: how many duties were planned over a period, how many were done and how many missed, with the list of misses ("ORT mock, Sun 21.12, not done").

The plan comes from the repeats of tasks: each day a task repeats on is one duty. Days before the task was made and days after today do not count. Today's tasks not done yet are not misses. A task is done when its report of the day says "Done".

The widget finds the tables of tasks and reports of the workspace itself. It splits by direction by the task's `direction` field, when there is one.
