# Rejected: an operator starting a line joins a `do` block to the next
# clause head, where no `do` block may stand outside brackets.
case x do
  a ->
    b
    case y do
      _ -> 1
    end
 |> {:d} ->
    e
end
