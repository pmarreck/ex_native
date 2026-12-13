# Rejected once: the top level expands before any module compiles, so the
# alias after the module stops the file before the module's error.
defmodule ExpanderReject do
  def f, do: undefined_variable
end

alias :lists
