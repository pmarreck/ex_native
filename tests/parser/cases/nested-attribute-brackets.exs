# Each `@` takes one bracket argument of its own; further brackets apply
# to the outer `@` (Elixir's bracket_at_expr), here after a literal.
@@true [1] [4]
@@@true [1] [2] [3]
@@true [1] [2].f[3] [4]
