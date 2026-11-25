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
      ["first-template", input] ->
        IO.puts(Regex.replace(~r/a(b)/, input, "[\\1]", global: false, global: true))
    end
  end

  def callbacks do
    case System.argv() do
      ["callback", input] ->
        suffix = "!"
        IO.puts(Regex.replace(~r/(a)?b/, input, fn full, capture, missing ->
          IO.puts(full)
          "[" <> capture <> "|" <> missing <> suffix <> "]"
        end))
      ["first-callback", input] ->
        IO.puts(Regex.replace(~r/(a)?b/, input, fn full, capture ->
          IO.puts(full)
          "[" <> capture <> "]"
        end, global: false))
      ["zero-arity", input] ->
        IO.puts(Regex.replace(~r//u, input, fn -> "|" end))
      ["no-match", input] ->
        IO.puts(Regex.replace(~r/q/, input, fn _ ->
          IO.puts("unexpected replacement")
          "unexpected"
        end))
      ["limit", input] ->
        IO.puts(Regex.replace(~r/(*LIMIT_MATCH=6)b|(a+)+$/, input, &mark/1))
      ["limit-first", input] ->
        IO.puts(Regex.replace(~r/(*LIMIT_MATCH=6)b|(a+)+$/, input, &mark/1, global: false))
      ["depth", input] ->
        IO.puts(Regex.replace(~r/(*LIMIT_DEPTH=1)(a+)+$/i, input, &mark/1))
      ["limit-options", input] ->
        regex = Regex.compile!("(*LIMIT_MATCH=1)(a+)+$", [:unicode])
        IO.puts(Regex.replace(regex, input, &mark/1))
    end
  end

  defp mark(_matched) do
    IO.puts("replacement called")
    "x"
  end
end
