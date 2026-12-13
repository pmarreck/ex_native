# Rejected: a string left open in the interpolation of a quoted atom after
# a dot is missing its terminator as a string, at its own quote, not as a
# function name.
a.:"b#{"
