# A module attribute read alone before the end of a function's body.
defmodule ExpanderCase.WarningsUselessAttribute do
  @value 1

  def f do
    @value
    :ok
  end
end
