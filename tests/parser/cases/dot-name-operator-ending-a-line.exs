# Accepted: an operator named after a `.` (`IO.in`) does not leave its line
# unfinished.
case x do
  a -> IO.in
  b -> 1
end
