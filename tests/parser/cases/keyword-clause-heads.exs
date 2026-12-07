# Accepted: keyword pairs in a clause head are one last list argument, whose
# value absorbs a `when`, and a head may span the line after a keyword key.
case x do
  file: {a, b} -> 1
  y, file: a -> 2
  file: a when b -> 3
  file:

  {_, _} -> 4
end
