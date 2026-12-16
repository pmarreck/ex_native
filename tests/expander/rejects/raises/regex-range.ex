# Without u, an escape above 255 cannot be represented.
defmodule ExpanderReject.RegexRange do
  def run, do: ~r/\x{100}/
end
