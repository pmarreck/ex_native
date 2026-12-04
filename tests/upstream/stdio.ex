defmodule NativeStdioPuts do
  def main do
    [word] = System.argv()
    IO.puts(:stdio, [word, ~c" α"])
    IO.puts(:stderr, [word, ~c" β"])
    IO.puts(IO.puts(:stderr, :ready) === :ok)
    IO.puts(:stderr, nil)
    IO.puts(:stderr, -170_141_183_460_469_231_731_687_303_715_884_105_728)
    IO.puts(:stderr, 1.25)
    IO.puts(:stdio, 1.0)
  end

  def invalid do
    IO.puts(:unsupported, "value")
  catch
    :error, reason -> IO.inspect(reason)
  end
end

defmodule NativeOptionalIntegerText do
  def main do
    [mode, text, radix] = System.argv()
    value = if mode == "binary", do: text, else: nil

    try do
      IO.puts(String.to_integer(value, parse_radix(radix)))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
  end

  defp parse_radix(radix) do
    IO.puts("radix evaluated")
    String.to_integer(radix)
  end
end
