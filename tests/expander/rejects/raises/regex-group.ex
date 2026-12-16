# The literal is rejected during expansion even though the function is never called.
defmodule ExpanderReject.RegexGroup do
  def run, do: ~r/(/
end
