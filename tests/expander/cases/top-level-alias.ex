# A top-level alias reaches the modules after it: their bodies, and the
# names their defmodule gives.
alias ExpanderTopLevel.Nested

defmodule ExpanderTopLevel.Nested do
  def value, do: :nested
end

defmodule ExpanderTopLevelUser do
  def value, do: Nested.value()
end

defmodule Nested.Child do
  def value, do: Nested
end
