defmodule NativeTupleUnions do
  def main do
    input = List.first(System.argv(), :none)
    value = cond do
      input === :none -> {:tag, 1}
      input === "bytes" -> {"tag", 7}
      input === "atom" -> :not_a_tuple
      true -> {3, false}
    end

    case value do
      {key, number} when is_integer(number) ->
        IO.puts(key)
        IO.puts(number)
      {key, false} ->
        IO.puts(key)
        IO.puts("boolean field")
      _ ->
        IO.puts("different shape")
    end

    nested = if input === "bytes", do: {:outer, {"inner", 9}}, else: {:outer, {:inner, 10}}
    case nested do
      {:outer, {key, value}} -> IO.puts(key); IO.puts(value)
    end
  end
end
