# A prefix right before a call without parentheses taking several
# arguments makes a map key before `=>`, in an update too.
%{-f a, b => c}
%{... f a, b => c}
%{x => 1, & ... g a, b => c}
%{@f a, b
=> c}
%{x | -f a, b => c}
