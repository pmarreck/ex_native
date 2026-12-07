# Keyword pairs may follow `when` among siblings after an expression ending
# in a `do` block, or in the first argument of a call taking one.
%{f do end when k: 1 => 2}
[f do end when k: 1]
%{f x when k: 1 do end | y}
[f x when k: 1 do end]
