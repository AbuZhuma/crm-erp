# Track item

An interface: an item of a plan gone through in order — a topic, a lesson, a project task. A slot takes the items of its track by «order», skipping closed and reserve ones. An item's hours are compared with the time spent, its «from» and «to» periods with the current period: so the day plan sees the items that drag on or fall behind.

Status options the code knows: `todo`, `doing`, `repeat`, `closed`, `reserve` (left out of the plan).

Optional fields: «what to master» is shown under the item, «search» as a button when the field has a link template (a video search by the query, say).
