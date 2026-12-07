# After `()` or several parenthesized arguments, a guard is a whole
# expression and may hold a `do` block.
fn () when f do end -> 1 end
fn (a, b) when f do end -> 1 end
fn () when f do end + 1 -> 1 end
case x do
  () when f do end -> 1
end
