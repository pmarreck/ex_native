defmodule NativeMapSize do
  defmodule Pair do
    defstruct [:name, :count]
  end

  def main do
    mode = List.first(System.argv(), "empty")
    value = input(mode)

    case value do
      alias_value when 0 < map_size(alias_value) ->
        IO.inspect({:positive, map_size(value), map_size(alias_value)})

      alias_value when not (map_size(alias_value) > 0) ->
        IO.inspect({:empty, map_size(value)})

      _ ->
        IO.puts("not a map")
    end

    case value do
      alias_value when is_atom(alias_value) or map_size(alias_value) > 0 ->
        IO.puts("atom or nonempty map")

      _ ->
        IO.puts("empty map")
    end
  end

  def rescued do
    mode = List.first(System.argv(), "bad")

    try do
      IO.inspect(map_size(input(mode)))
    rescue
      exception in BadMapError ->
        IO.inspect(exception)
        IO.puts(Exception.message(exception))
    end
  end

  defp input(mode) do
    IO.puts("input")

    case mode do
      "empty" -> %{}
      "plain" -> %{count: 2}
      "struct" -> %Pair{name: "pair", count: 2}
      _ -> :incorrect
    end
  end
end
