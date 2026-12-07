# After `()` or several parenthesized arguments, a guard is a whole
# expression, operators looser than `when` included.
(() when a \\ b -> 1)
((a, b) when x \\ y -> 1)
(() when x <- y -> 1)
fn () when a when k: 1 -> 2 end
