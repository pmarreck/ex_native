defmodule RaiseMacro do
  defmacro explode, do: raise("expansion failed")
end
defmodule BrokenExpansion do
  require RaiseMacro
  def main, do: RaiseMacro.explode()
end
