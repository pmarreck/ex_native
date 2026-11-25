defmodule NativeListEffects do
  def main do
    input = System.argv()
    list = if List.first(input) == "missing", do: :bad, else: input

    try do
      IO.puts(List.last(list, fallback()))
    rescue
      FunctionClauseError -> IO.puts("FunctionClauseError")
    end

    IO.puts(if List.flatten([[1, [], [2]]], [[], 3]) === [1, 2, [], 3], do: :ok, else: :fail)
    choices = if List.first(input) == "missing", do: [1.0], else: input
    IO.puts(:lists.member(1, choices))
    IO.puts(:lists.member("final", choices))
    IO.puts(:lists.member(mark("needle", {"record", 1}), mark("list", [1, {"record", 1}])))
    IO.puts(List.to_charlist(["a", [<<0xE2>>, <<0x82, 0xAC>>], 0x1F638]) == ~c"a€😸")

    case List.first(input) do
      "missing" ->
        try do
          List.to_charlist(["x", -1])
        rescue
          UnicodeConversionError -> IO.puts("invalid code point")
        end

      "value" ->
        try do
          List.to_charlist([<<0xE2, 0x82>>])
        rescue
          UnicodeConversionError -> IO.puts("incomplete encoding")
        end

      _ -> :ok
    end
  end

  def wrap do
    argv = System.argv()

    value =
      case List.first(argv) do
        nil -> nil
        "scalar" -> 17
        "atom" -> :example
        "list" -> ["a", "b"]
        _ -> argv
      end

    result = List.wrap(mark("evaluated argument", value))
    IO.puts(length(result))
    IO.puts(result === [])
    IO.puts(result === [17])
    IO.puts(result === [:example])
    IO.puts(result === ["a", "b"])
    IO.puts(result === argv)
  end

  defp mark(label, value) do
    IO.puts(label)
    value
  end

  defp fallback do
    IO.puts("evaluated fallback")
    "empty"
  end
end
