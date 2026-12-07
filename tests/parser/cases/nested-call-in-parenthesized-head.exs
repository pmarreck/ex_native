# A call without parentheses first in a parenthesized head takes the
# items after it as its arguments, as `foo f a, b` does.
fn (f a, b) -> 1 end
fn (f a, b, c) when x -> 1 end
fn (f a, b), c -> 1 end
fn (_ & .., ...) -> 1 end
fn (f a, b, k: 1) -> 1 end
