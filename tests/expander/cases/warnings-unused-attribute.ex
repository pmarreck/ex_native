# A module attribute set again after its last read, and never read since.
defmodule ExpanderCase.WarningsUnusedAttribute do
  @read 1
  def f, do: @read
  @read 2
end
