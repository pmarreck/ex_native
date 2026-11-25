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

  def improper do
    mode = List.first(System.argv())

    tail =
      case mode do
        "proper" -> [2, 3]
        "cons" -> [2 | :last]
        _ -> :tail
      end

    list = [mark("head evaluated", 1) | mark("tail evaluated", tail)]
    IO.puts(inspect(list))
    IO.puts(is_list(list))
    IO.puts(List.improper?(list))
    IO.puts(List.wrap(list) === list)
    IO.puts(inspect(hd(list)))
    IO.puts(inspect(tl(list)))
    map = %{payload: mode}
    IO.puts(map_size(map))

    try do
      IO.puts(length(map))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end
    IO.puts(List.first(list, mark("default evaluated", 0)))
    IO.puts(List.first!(list))

    try do
      IO.puts(List.last(list))
    rescue
      FunctionClauseError -> IO.puts("last fails")
    end
    IO.puts(list == [1.0, 2 | :last])
    IO.puts(list === [1.0, 2 | :last])
    IO.puts(list === [1, 2 | :last])

    case list do
      [x, 2 | rest] ->
        IO.puts(x)
        IO.puts(inspect(rest))

      [x | rest] ->
        IO.puts(x)
        IO.puts(inspect(rest))
    end

    case list do
      [1, 2, 3] -> IO.puts("proper literal")
      [_ | :tail] -> IO.puts("ends with tail atom")
      [_ | [_ | :last]] -> IO.puts("nested cons pattern")
    end

    case list do
      input when length(input) >= 0 -> IO.puts("proper length")
      _ -> IO.puts("no length")
    end

    try do
      IO.puts(length(list))
    rescue
      error in ArgumentError -> IO.puts(Exception.message(error))
    end

    try do
      List.improper?(:bad)
    rescue
      FunctionClauseError -> IO.puts("bad argument")
    end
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
