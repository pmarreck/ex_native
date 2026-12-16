# The E modifier requests the exported pattern. It still has to compile.
defmodule ExpanderReject.RegexExport do
  def run, do: ~r/(/E
end
