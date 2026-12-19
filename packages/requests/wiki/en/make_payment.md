# Make the payment

A button on an approved request with an amount. It asks for the payment date and makes a
payment for the request's amount in the payments table. Then the rule "Payment closes the
request", if it is on, moves the request to "Paid" by itself.

The action runs as the member who pressed, with their rights: they need the right to this
action and the right to create payments.
