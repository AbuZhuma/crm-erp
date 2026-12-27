# Button

An action a person starts: "Make the payment", "Close the whole day". A button belongs to a table and does the same steps rules do.

| Key | Meaning |
|---|---|
| `on` | `record` — a button at a record and over selected rows; `collection` — in the table's head |
| `confirm` | A question before it runs |
| `where` | For `record`: which records show the button (see "Condition") |
| `needs` | For `record`: fields that must be filled |
| `input` | Fields of a dialog the person fills before it runs. Their values are `@input.<field>` |
| `targets` | Other tables its steps work with. Its own table is always `self` |
| `do` | The steps (see "Steps") |

**The right to a button** is the atom `action.<button>`, `action.*` every button. Rights to whatever the steps do are checked as well.
