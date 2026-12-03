defmodule NativeTupleUpdateContract do
  def main do
    IO.inspect(update(1, {123, :kept, "last"}, "new"))
    IO.inspect(update(2, {123, :kept, "last"}, "new"))
    IO.inspect(update(3, {123, :kept, "last"}, "new"))
    IO.inspect(update(2, {1, 2, 3}, 4))
    IO.inspect(put({:a, 2}, 0, 3))
    IO.inspect(invalid_put({:a}, :index))
    IO.inspect(invalid_put({:a}, 0.0))
    IO.inspect(invalid_put({:a}, -1))

    for shape <- [:short, :long, :invalid] do
      IO.inspect(vary_tuple(shape))
    end

    IO.inspect(invalid(:bad, :tuple))
    IO.inspect(invalid(0, :tuple))
    IO.inspect(invalid(-1, :tuple))
    IO.inspect(invalid(2, :tuple))
    IO.inspect(invalid(1000000000000000000000000, :tuple))
    IO.inspect(invalid(-1000000000000000000000000, :tuple))
    IO.inspect(invalid(:bad, {1}))
    IO.inspect(invalid(0, {1}))
    IO.inspect(invalid(2, {1}))
    IO.inspect(invalid(1, {}))
    IO.inspect(invalid(1000000000000000000000000, {1}))
  end

  defp update(index, tuple, value), do: :erlang.setelement(index, tuple, value)
  defp put(tuple, index, value), do: put_elem(tuple, index, value)

  defp invalid_put(tuple, index) do
    _ = put_elem(tuple, index, :replacement)
    :unexpected_success
  rescue
    error in [ArgumentError, ArithmeticError] -> Exception.message(error)
  end

  defp vary_tuple(shape) do
    input = case shape do
      :short -> {:a}
      :long -> {1, "kept"}
      :invalid -> :invalid
    end

    try do
      :erlang.setelement(1, input, :replacement)
    rescue
      error in ArgumentError -> Exception.message(error)
    end
  end

  defp invalid(index, tuple) do
    _ = :erlang.setelement(index, tuple, :replacement)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
