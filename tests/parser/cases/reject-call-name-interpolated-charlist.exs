# Rejected: a charlist left open in the interpolation of a quoted function
# name is missing its terminator as a string, at its own quote, not as a
# function name (character mutation seed 765 found the string form).
a."b#{'
