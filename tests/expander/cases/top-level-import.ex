# A top-level import reaches the modules after it.
import Bitwise

defmodule ExpanderTopLevelImport do
  def value(a), do: bnot(a)
end
