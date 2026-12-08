# Elixir reads a `+` or `-` after an identifier and a space as a sign
# when anything but a space, the sign again, `/`, `>` or `\` follows it:
# a comment there makes a call (`a -# note` is `a(-b)`), while a space
# before the comment, a newline or a continued line keeps the operator.
a -# note
b

a +# note
b

a - # note
b

a -
b

a -\
b
