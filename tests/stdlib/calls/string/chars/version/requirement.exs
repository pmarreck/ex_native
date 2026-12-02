defmodule StdlibCalls.String.Chars.Version.Requirement do
  def calls do
    for number <- 1..25, operator <- ["", "== ", "~> ", ">= "],
      do: {:to_string, [Version.parse_requirement!(operator <> "#{number}.2.3")]}
  end
end
