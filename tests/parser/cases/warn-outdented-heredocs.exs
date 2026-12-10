# Accepted: a heredoc warns once, at its first line indented less than its
# closing delimiter (at the opening delimiter's column), but not for a blank
# line or space before an interpolation; sigil and single-quoted heredocs
# too.
x = """
  a

    #{1}
 b
c
  """
y = ~S"""
  a
 b
  """
z = '''
   a
  b
   '''
w = """

  ok
  """
