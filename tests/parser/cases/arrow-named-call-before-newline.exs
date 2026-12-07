# Accepted: a call named `->` records no end_of_expression, as Elixir's
# parser marks a `->` node only on a clause's body.
->/ / ^?x
1
