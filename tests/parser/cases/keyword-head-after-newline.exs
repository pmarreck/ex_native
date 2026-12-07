# Keyword pairs may start a parenthesized clause head on the line after
# its `(`.
fn (
k: f) -> 1 end
fn (

k: f, j: 2) when x -> 1 end
(
(
k: x) -> 1)
