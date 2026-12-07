# Accepted: an operator starting a line joins it to the line before, so the
# last expression of a clause body becomes part of the next clause head,
# while the body keeps its other expressions.
case x do
  a ->
    b
    c
  <- d -> e

  f ->
    g
    h
 |> {:i} ->
    j

  k ->
    l
    m
  | n -> o
end
