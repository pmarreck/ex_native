defmodule NativeStringRegexIntegerContract do
  def main do
    for {source, options, inputs} <- [
          {"^foo$", "i", ["FOO", "foo", "food", "xfoo"]},
          {"^(\\p{L}+)-\\1$", "iu", ["É-é", "β-β", "A-b", "0-0", <<255>>]},
          {"^x$", "ms", ["x", "y\r\nx\r\nz", "xx", "y\nx\nz"]},
          {"a\\x00b", "", [<<97, 0, 98>>, <<97, 98>>, <<0, 97, 0, 98>>]},
          {"a(?=b)", "", ["ab", "ac", "cab", ""]},
          {"", "", ["", "ab", <<0>>]}
        ] do
      compiled = compile(source, options)

      for input <- inputs do
        IO.inspect(match(input, compiled))
      end
    end

    for radix <- :lists.seq(0, 38),
        input <- [
          "", "0", "-0", "+10", "-10", "101", "ABC", "abc", "Z", "z", "0xFF", " 10",
          "10\n", "1_0", "+", "-", "中", <<255>>, "123456789012345678901234567890123456789"
        ] do
      IO.inspect(integer(input, radix))
    end

    :ok
  end

  defp compile(source, ""), do: Regex.compile!(source, "")
  defp compile(source, "i"), do: Regex.compile!(source, "i")
  defp compile(source, "iu"), do: Regex.compile!(source, "iu")
  defp compile(source, "ms"), do: Regex.compile!(source, "ms")

  defp match(input, compiled) do
    String.match?(input, compiled)
  rescue
    ArgumentError -> :argument_error
  end

  defp integer(input, radix) do
    String.to_integer(input, radix)
  rescue
    ArgumentError -> :argument_error
  end
end
