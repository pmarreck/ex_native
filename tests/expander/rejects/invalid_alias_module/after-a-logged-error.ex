# Rejected once: the module body expands before its definitions run, so
# the alias stops the file before the undefined variable is reached.
defmodule ExpanderReject do
  def f, do: undefined_variable
  alias :lists
end
