# `//` as a prefix before a call without parentheses taking several
# arguments makes a map key before `=>`.
%{// f a, b => c}
%{
//
f ..., a => ...f, :a?}
