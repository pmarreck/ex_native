# A call without parentheses under prefixes, or on the right of an
# operator, first in parentheses before `->` takes their commas: the
# parentheses hold one argument.
fn (&f a, b) -> 1 end
fn (& + f "k": 1, j: 2) -> 1 end
fn (x = f a, b) -> 1 end
fn (-f a, b) when x -> 1 end
fn (!f a, b) -> 1 end
fn (f.g a, b) -> 1 end
fn (f k: 1, j: 2) -> 1 end
