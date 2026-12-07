# A clause body of `..` or `...` alone ends at the newline: neither takes
# an operand across it, so the next line may start another clause.
case x do
  a -> ..
  b -> 1
end
case x do
  a -> ...
  b -> 1
end
(
-> ..
~r/a/i
-> )
case x do
  a -> 1 ..
  2
end
