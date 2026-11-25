# RPN text cleanup from elixir-snippets at 5f5ee26.
defmodule RPNForthThing do
  def remove_backslashed_text(input) when is_binary(input) do
    Regex.replace(~r/\\(?:[^\n])*\n/m, input, "\n")
  end
end

defmodule NativeRegexReplace do
  def main do
    case System.argv() do
      ["rpn", input] -> IO.puts(RPNForthThing.remove_backslashed_text(input))
      ["plain", pattern, input, replacement] ->
        IO.puts(Regex.replace(Regex.compile!(pattern), input, replacement))
      ["unicode", pattern, input, replacement] ->
        IO.puts(Regex.replace(Regex.compile!(pattern, "u"), input, replacement))
    end
  end
end
