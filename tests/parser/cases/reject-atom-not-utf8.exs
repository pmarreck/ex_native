# Rejected: escapes leave a quoted atom bytes that are not UTF-8, which
# Elixir names from the first of them to the end of the atom.
:"ab\xFFcd"
