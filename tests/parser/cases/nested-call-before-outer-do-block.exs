# Among siblings, a call without parentheses taking several arguments
# may stand first in the arguments of an outer call that takes a `do`
# block, which makes it a block expression.
[f g a, 1 do end]
[x, case f a, b do _ -> 1 end]
{f -g a, 1 do end, 2}
foo(x, f h g a, 1 do end)
%{f g a, 1 do end => 2}
