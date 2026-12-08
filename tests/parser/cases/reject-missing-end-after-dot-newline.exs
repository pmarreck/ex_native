# A `do` after a `.` and a newline keeps the indentation of the line
# before, so it is not compared with the enclosing `do`: no hint.
defmodule M do
  def f do
    x.
  g do
  end
end
