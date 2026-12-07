# Accepted: a struct whose name is a map, its braces on a later line, as a
# clause head.
case x do
  a -> 1
  %%{o: 1}

  {p, q} -> 2
end
