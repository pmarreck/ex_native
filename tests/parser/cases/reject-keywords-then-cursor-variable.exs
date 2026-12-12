# Rejected: after keywords in a call without parentheses only the call
# `__cursor__()` may follow; the variable `__cursor__` is the error at the
# comma, as any other expression is (the parser panicked on it).
foo a: 1, __cursor__
