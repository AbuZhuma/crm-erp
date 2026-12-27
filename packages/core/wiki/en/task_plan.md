# Plan and fact

A widget kind: how many tasks were planned over a period, how many were done and how many missed, with the list of misses.

The plan is counted from the repeats of tasks: each day a task falls on is one task in the plan. Days before the task was made and after today do not count; today's open tasks are not missed yet. A task is done when its report of the day says «Done».

The widget finds the task and report tables of the workspace itself. The split goes by the task's `direction` field, if it has one.
