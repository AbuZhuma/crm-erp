# Payment closes the request

When a payment appears in the payments table, the request it points to moves to “Paid”
by itself, through the “Mark as paid” step of the approval process.

The rule acts as the person who turned it on, with their rights: if they may not take
“Mark as paid”, the run fails and the rule stops with the reason.
