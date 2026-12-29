# Long text

Text of several lines. Options: `min_len`, `max_len` (100,000 by default, at most 1,000,000).

## Notebook

`notebook = true` makes the field the notebook of the record's page. A table has one notebook at most: given to another field, it leaves the one that had it. In an own table the notebook is set in «Table fields» with the «Notebook» button.

- **The record's page** (`/w/{workspace}/s/{section}/r/{record}`) opens from a lesson's topic in the «Day» block and with «Open as a page» in the record panel.
- **On the left** the notebook, large. One writes at once: the text saves itself a second and a half after typing stops, on leaving the field and on leaving the page. Offline, the edit waits on the device.
- **On the right** the record's other fields to read and its related records — records of other tables that refer to it, such as the sessions and mistakes of a topic.
- **«Edit»** opens the usual record form.

## Text to read

`reading = true`: a text read as a whole, such as a lesson. The record's page does not print it on the right; a «read» link opens it in a new tab on a page of its own, `/read/{workspace}/{record}/{field}`: only the record's name and the text, on white, in large type.

- The text is Markdown: `##` headings, lists, **bold**, tables, code. HTML inside shows as text.
- Only those who may read the record and the field see the page.
- In an own table it is set in the field's menu in the builder: «Text to read».
