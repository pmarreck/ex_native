# Accepted: `<-` and `\\` bind looser than `when` yet stay within a clause
# head, and a comma after a guard continues the head's arguments.
case x do
  integer when is_integ <- er(integer) -> integer
  a \\ c -> d
  y when a, b -> 1
  w, y when a, b when c -> 2
end
