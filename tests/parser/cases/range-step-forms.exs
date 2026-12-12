# Accepted: a range's step after `//` and a newline (ternary_op_eol ->
# ternary_op eol), and a step that is a call without parentheses taking
# several arguments (no_parens_op_expr -> ternary_op_eol no_parens_expr).
1..2 //
  3

1..2 // foo a, b
