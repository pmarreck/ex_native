# Accepted: a struct's name is any term under unary prefixes, with no binary
# operator: here a map whose braces follow on a later line, literals, a
# capture placeholder, a bitstring, `...`, `not` and an anonymous function.
%%{a: 1}

{b}
%1{}
%"a"{}
%&1{}
%<<>>{}
%...{}
%not a{}
%fn -> 1 end{}
