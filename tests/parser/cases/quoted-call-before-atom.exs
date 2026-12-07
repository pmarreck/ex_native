# Accepted: a quoted string is a keyword key only with whitespace after
# its `:`; otherwise the `:` starts the next token, so after a `.` the
# quoted name is called with the atom (`x."q":c` is `x.q(:c)`).
x."q":c
x.'q':c
1 .
'q':c
