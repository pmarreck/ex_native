defmodule NativeTupleArity do
  def main do
    [mode] = System.argv()
    value =
      case mode do
        "pair" -> {:pair, "two"}
        "triple" -> {:triple, 12, "three"}
        "other" -> {1, "many"}
        _ -> 0
      end

    case value do
      term when is_tuple(term) and 2 == tuple_size(term) ->
        IO.puts(elem(term, 1))

      term when is_tuple(term) and tuple_size(term) > 2 ->
        IO.puts(elem(term, 2))

      _ ->
        IO.puts("scalar")
    end

    case value do
      term when not (tuple_size(term) == 2) -> IO.puts("larger tuple")
      _ -> IO.puts("fallthrough")
    end

    try do
      IO.puts(tuple_size(value))
    rescue
      ArgumentError -> IO.puts("expected tuple")
    end
  end
end
