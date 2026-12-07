# Rejected: a line starting with `..` continues the body before it, so the
# arrow after the next line follows that body with no separator.
x = (
->
f
..
g
-> )
