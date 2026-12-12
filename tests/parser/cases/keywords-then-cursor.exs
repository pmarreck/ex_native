# Accepted: an expression after a keyword list is an error, except
# `__cursor__()`, which Code.Fragment places where it completes code: in
# call arguments without parentheses (call_args_no_parens_kw), with them
# (kw_call) and in a list (kw_data).
foo a: 1, __cursor__()
f(a: 1, __cursor__())
[a: 1, __cursor__()]
