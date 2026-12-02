defmodule NativeEnumerableRange do
  defstruct [:range]
end

defimpl Enumerable, for: NativeEnumerableRange do
  def count(%{range: range}), do: Enumerable.count(range)
  def member?(%{range: range}, value), do: Enumerable.member?(range, value)
  def slice(%{range: range}), do: Enumerable.slice(range)
  def reduce(%{range: range}, command, reducer), do: Enumerable.reduce(range, command, reducer)
end

defmodule NativeStdlibEnumerable do
  def main do
    list([0, 4, 1])
    range(10..0//-2)
    range(0..10//2)
    range(10..0//2)
    range(10_000_000_000_000_000_000..10_000_000_000_000_000_010//2)
    map(%{a: 1, b: 2})
    map(%{__struct__: 1})
    IO.inspect(Enumerable.count(%{a: :b}))
    function(fn command, reducer -> Enumerable.reduce([1, 2, 3], command, reducer) end)
    metadata(fn value -> value end)
    custom(%NativeEnumerableRange{range: 3..9//2})
    suspension([1, 2, 3])
    suspension(1..3)
    suspension(%NativeEnumerableRange{range: 3..9//2})
    empty_suspend()
    mixed_source(true)
    mixed_source(false)
    mixed_sequence(true)
    mixed_sequence(false)
  end

  def tagged_map, do: Enumerable.count(%{__struct__: :unknown})

  defp list(source) do
    IO.inspect(
      {Enumerable.count(source), Enumerable.member?(source, 4), Enumerable.member?(source, 4.0)}
    )

    case Enumerable.slice(source) do
      {:ok, size, slice} -> IO.inspect({:ok, size, slice.(0, 0, 1)})
      {:error, module} -> IO.inspect({:error, module})
    end

    sum(source)
  end

  defp range(source) do
    IO.inspect(
      {Enumerable.count(source), Enumerable.member?(source, 4), Enumerable.member?(source, 4.0)}
    )

    {:ok, size, slicer} = Enumerable.slice(source)
    if size >= 5, do: IO.inspect({size, slicer.(0, 3, 2)})
    sum(source)
  end

  defp map(source) do
    IO.inspect(
      {Enumerable.count(source), Enumerable.member?(source, {:a, 1}),
       Enumerable.member?(source, {:a, 1.0})}
    )

    {:ok, size, to_list} = Enumerable.slice(source)
    IO.inspect({size, List.keysort(to_list.(source), 0)})

    {:done, total} =
      Enumerable.reduce(source, {:cont, 0}, fn {_, x}, total -> {:cont, x + total} end)

    IO.inspect({:map_sum, total})
  end

  defp metadata(source) do
    IO.inspect(Enumerable.count(source))
    IO.inspect(Enumerable.member?(source, 1))
    IO.inspect(Enumerable.slice(source))
  end

  defp function(source) do
    metadata(source)
    sum(source)
  end

  defp custom(source) do
    IO.inspect(
      {Enumerable.count(source), Enumerable.member?(source, 5), Enumerable.member?(source, 5.0)}
    )

    {:ok, size, slicer} = Enumerable.slice(source)
    IO.inspect({size, slicer.(1, 2, 2)})
    sum(source)
  end

  defp sum(source) do
    {:done, total} = Enumerable.reduce(source, {:cont, 0}, fn x, total -> {:cont, x + total} end)
    IO.inspect({:sum, total})
  end

  defp suspension(source) do
    reducer = fn item, acc ->
      IO.inspect({:visited, item})
      {:suspend, item + acc}
    end

    {:suspended, first, resume} = Enumerable.reduce(source, {:cont, 0}, reducer)
    IO.inspect({:suspended, first})
    {:suspended, second, resume} = resume.({:suspend, first + 10})
    IO.inspect({:suspended, second})
    {:suspended, third, resume} = resume.({:cont, second})
    IO.inspect({:suspended, third})
    {:halted, halted} = resume.({:halt, third})
    IO.inspect({:halted, halted})
  end

  defp empty_suspend do
    {:ok, 0, slice} = Enumerable.slice([])
    IO.inspect({:empty_slice, slice.(0, 0, 1)})
    reducer = fn _item, _acc -> raise "unexpected item" end
    {:suspended, 1, resume} = Enumerable.reduce([], {:suspend, 1}, reducer)
    {:done, value} = resume.({:cont, 2})
    IO.inspect({:done, value})
    {:halted, value} = Enumerable.reduce([], {:halt, 3}, reducer)
    IO.inspect({:halted, value})
  end

  defp mixed_source(custom?) do
    source = if custom?, do: %NativeEnumerableRange{range: 1..5//2}, else: %{value: 7}
    {:ok, size, _slicer} = Enumerable.slice(source)

    {:done, total} =
      Enumerable.reduce(source, {:cont, 0}, fn
        {_, item}, acc -> {:cont, item + acc}
        item, acc -> {:cont, item + acc}
      end)

    IO.inspect({:mixed, Enumerable.count(source), Enumerable.member?(source, 3), size, total})
  end

  defp mixed_sequence(range?) do
    source = if range?, do: 2..8//2, else: [1, 3, 5]

    descriptor =
      case Enumerable.slice(source) do
        {:ok, size, slicer} -> {size, slicer.(1, 2, 1)}
        {:error, module} -> {:error, module}
      end

    {:done, total} =
      Enumerable.reduce(source, {:cont, 0}, fn item, acc -> {:cont, item + acc} end)

    IO.inspect(
      {:sequence, Enumerable.count(source), Enumerable.member?(source, 3), descriptor, total}
    )
  end
end
