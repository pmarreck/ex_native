# A prefix operator before a call with a `do` block takes the whole
# expression after it (`unmatched_expr -> unary_op_eol expr`).
-f do end + 1
!f do end when x
@f do end :: x
not f do end ** y
...f do end when x
& f do end :: x
^f do end <- y
x = -f do end + 1
1 + -f do end * 2
-f do end = x
-f(1) do end + 1
@f do end |> g + 1
- -f do end + 1
