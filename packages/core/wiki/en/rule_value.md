# Values

What rule steps, steps of processes (`set`) and buttons fill fields with. Besides a plain value (`"approved"`, `100`) a word may be written that the server fills in when it runs:

| Word | What it becomes |
|---|---|
| `@today` | Today's date |
| `@now` | The current date and time |
| `@me` | Whoever the step runs on behalf of |
| `@record.id` | The ID of the record that set the rule off |
| `@record.<field>` | A field of that record |
| `@input.<field>` | What the person entered in the button's dialog |
| `@member.<field>` | The workspace member whose abuzhuma login or ID is in a text field of the record |

In text, words go in braces: `"Payment for {record.title}"`, `"Report for {today}"`, `"{input.note}"`. Braces themselves are `{{` and `}}`.

A filled-in value is checked like one typed by hand: a date never lands in a number field.
