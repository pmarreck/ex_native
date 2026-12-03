defmodule NativeUniqueIntegerContract do
  def sequential do
    IO.inspect(:erlang.unique_integer() != System.unique_integer())
    IO.inspect(:erlang.unique_integer([:positive, :positive]) > 0)
    first = :erlang.unique_integer([:monotonic])
    IO.inspect(System.unique_integer([:monotonic, :monotonic]) > first)
    first = System.unique_integer([:positive, :monotonic])
    IO.inspect(first > 0)
    IO.inspect(:erlang.unique_integer([:monotonic, :positive]) > first)
    IO.inspect(invalid(:bad))
    IO.inspect(invalid([:positive, :bad]))
    IO.inspect(invalid([:positive | :improper]))
  end

  def actors do
    sequential()
    parent = self()
    before = :erlang.unique_integer([:monotonic])
    one = spawn(fn -> send(parent, {:value, self(), :erlang.unique_integer([:monotonic])}) end)
    two = spawn(fn -> send(parent, {:value, self(), :erlang.unique_integer([:monotonic])}) end)
    first = receive do {:value, ^one, value} -> value end
    second = receive do {:value, ^two, value} -> value end
    after_both = :erlang.unique_integer([:monotonic])
    IO.inspect({before < first, before < second, first != second})
    IO.inspect({first < after_both, second < after_both})
  end

  defp invalid(modifiers) do
    _ = System.unique_integer(modifiers)
    :unexpected_success
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
