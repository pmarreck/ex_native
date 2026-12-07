# A prefix before a remote call without parentheses taking several
# arguments makes a map key before `=>`.
%{^ x.a f, b => c}
%{^ ....a f, b => c}
