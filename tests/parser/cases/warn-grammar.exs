# Accepted: the grammar warns of a trailing comma in call arguments, a
# pipe into a call without parentheses, `not a in b` and `!a in b`, a stab
# clause with nothing after `->`, empty parentheses and a keyword whose
# value is a call without parentheses.
f(a, b: 1,)
x |> f 1, 2
not a in b
!a in b
fn -> end
f ()
f a, b: g c, d
