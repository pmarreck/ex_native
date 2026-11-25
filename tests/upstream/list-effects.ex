defmodule NativeListEffects do
  def variable_improper do
    [argument] = System.argv()
    count = String.to_integer(argument)
    value = improper_chain(count)
    IO.puts(is_list(value))
    try do
      IO.puts(List.improper?(value))
    rescue
      FunctionClauseError -> IO.puts("improper? error")
    end
    IO.puts(inspect(value))
    IO.puts(inspect(List.wrap(value)))
    IO.puts(value === [2, 1 | :terminal])
    IO.puts([0 | value] == [0, 2.0, 1.0 | :terminal])

    prefix = List.duplicate(:prefix, rem(count, 3))
    IO.puts(inspect(mark("left", prefix) ++ mark("right", value)))
    suffix = if count == 3, do: ["proper"], else: [:one, :two | 17]
    IO.puts(inspect(prefix ++ suffix))

    case value do
      [first, second | rest] ->
        IO.puts(first)
        IO.puts(second)
        IO.puts(inspect(rest))
      [first | rest] ->
        IO.puts(first)
        IO.puts(inspect(rest))
      :terminal -> IO.puts("empty")
    end

    if is_list(value) do
      IO.puts(hd(value))
      IO.puts(inspect(tl(value)))
      IO.puts(List.first(value))
    end

    try do
      IO.puts(length(value))
    rescue
      ArgumentError -> IO.puts("length error")
    end
  end

  defp improper_chain(0), do: :terminal
  defp improper_chain(number), do: [number | improper_chain(number - 1)]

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
