# In parentheses before `->`, a keyword value may be a call without
# parentheses taking the items after it, as in a call's arguments without
# parentheses (Elixir warns).
fn (k: f a, b) -> 1 end
fn (x, k: f a, b) -> 1 end
fn (k: f a, b, j: 1) -> 1 end
fn (k: 1, j: f a, b) when x -> 1 end
fn (k: f a when b, c) -> 1 end
