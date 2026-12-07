# Rejected: `<-` after a `do` block's `end` puts the block in a clause head.
case z do
  a ->
    b
    case x do
      _ -> 1
    end<-

  _ ->
    2
end
