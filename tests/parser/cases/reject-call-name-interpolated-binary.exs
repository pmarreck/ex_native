# Rejected: `<<` in the interpolation of a quoted function name opens a
# binary, since Elixir reads the code afresh, not an operator named after
# the dot; the interpolation itself is the error, at the quote.
a."b#{<<x>>}"
