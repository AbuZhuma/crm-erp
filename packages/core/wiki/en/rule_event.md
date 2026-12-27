# Events

What sets a rule off. A rule watches the records of one of its targets (`target`) and runs when something happens to a record:

| Event | When |
|---|---|
| `record.created` | A record is created |
| `record.updated` | A record is changed. `changed` — only if one of these fields changed |
| `record.deleted` | A record is moved to the trash |
| `process.transitioned` | A record took a step of a process. `process` and `transition` narrow it to a process or one step |

`where` — conditions on the record after the event, as in filters (see "Condition"). Instead of an event a rule may run on a schedule (see "Schedule").

A rule's steps run on behalf of whoever turned it on, with their rights. Rules may set each other off, but a chain stops at the fifth link.
