# Decimal

An exact decimal number. Stored as an integer times 10^`scale` (2 by default, at most 12). The API sends it as a string: `"12.50"`. Extra digits after the point are an error, nothing is rounded. Options: `scale`, `min`, `max` (as strings).
