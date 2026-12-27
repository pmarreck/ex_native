defmodule EmptyStack do
  # Each overload of these functions raises Enum.EmptyError from a clause of
  # its own, and random/1 and reduce/2 also depend on the kind of source.
  def handled do
    lists()
    ranges()
    streams()
    fallbacks()
    :ok
  end

  # Actor programs have no random numbers yet.
  def randoms do
    seen(fn -> {:ok, Enum.random(empty())} end)
    seen(fn -> {:ok, Enum.random(1..none()//1)} end)
    seen(fn -> {:ok, Enum.random(Stream.map(empty(), &never/1))} end)
    seen(fn -> {:ok, Enum.random([7 | empty()])} end)
    seen(fn -> {:ok, Enum.random(4..(none() + 4))} end)
    :ok
  end

  def watched do
    monitored(fn -> {:ok, Enum.min_max(empty())} end)
    monitored(fn -> {:ok, Enum.reduce(empty(), &never/2)} end)
    monitored(fn -> Enum.max_by(empty(), &never/1) end)
    monitored(fn -> {:ok, Enum.reduce(1..none()//1, &never/2)} end)
    monitored(fn -> {:ok, Enum.min_max(Stream.map(empty(), &never/1))} end)
    monitored(fn -> {:ok, again(empty())} end)
  end

  defp lists do
    seen(fn -> {:ok, Enum.max(empty())} end)
    seen(fn -> {:ok, Enum.max(empty(), &never/2)} end)
    seen(fn -> {:ok, Enum.max(empty(), :desc)} end)
    seen(fn -> {:ok, Enum.max(dates(), Date)} end)
    seen(fn -> {:ok, Enum.min(empty())} end)
    seen(fn -> {:ok, Enum.min(empty(), &never/2)} end)
    seen(fn -> {:ok, Enum.max_by(empty(), &never/1)} end)
    seen(fn -> {:ok, Enum.max_by(empty(), &never/1, &never/2)} end)
    seen(fn -> {:ok, Enum.min_by(empty(), &never/1)} end)
    seen(fn -> {:ok, Enum.min_by(empty(), &never/1, &never/2)} end)
    seen(fn -> {:ok, Enum.min_max(empty())} end)
    seen(fn -> {:ok, Enum.min_max(empty(), &never/2)} end)
    seen(fn -> {:ok, Enum.min_max_by(empty(), &never/1)} end)
    seen(fn -> {:ok, Enum.min_max_by(empty(), &never/1, &never/2)} end)
    seen(fn -> {:ok, Enum.reduce(empty(), &never/2)} end)
    # As a last call, the library function replaces its caller.
    seen(fn -> {:ok, last(empty())} end)
    :ok
  end

  defp ranges do
    seen(fn -> {:ok, Enum.max(1..none()//1)} end)
    seen(fn -> {:ok, Enum.min(1..none()//1, &never/2)} end)
    seen(fn -> {:ok, Enum.max_by(1..none()//1, &never/1)} end)
    seen(fn -> {:ok, Enum.min_max(1..none()//1)} end)
    seen(fn -> {:ok, Enum.min_max_by(1..none()//1, &never/1)} end)
    seen(fn -> {:ok, Enum.reduce(1..none()//1, &never/2)} end)
    :ok
  end

  defp streams do
    seen(fn -> {:ok, Enum.max(Stream.map(empty(), &never/1))} end)
    seen(fn -> {:ok, Enum.min_by(Stream.map(empty(), &never/1), &never/1)} end)
    seen(fn -> {:ok, Enum.min_max(Stream.map(empty(), &never/1))} end)
    seen(fn -> {:ok, Enum.reduce(Stream.map(empty(), &never/1), &never/2)} end)
    :ok
  end

  # A fallback of the program, and sources that are not empty.
  defp fallbacks do
    seen(fn -> {:ok, Enum.max(empty(), fn -> none() end)} end)
    seen(fn -> {:ok, Enum.min_max(empty(), fn -> {none(), 1} end)} end)
    seen(fn -> {:ok, Enum.max_by(empty(), &never/1, fn -> none() end)} end)
    seen(fn -> {:ok, Enum.max([3 | empty()], fn a, b -> a >= b end)} end)
    seen(fn -> {:ok, Enum.min_max([3, 1, 2])} end)
    seen(fn -> {:ok, Enum.reduce([1, 2, 3], fn a, b -> a + b end)} end)
    seen(fn -> {:ok, Enum.reduce(1..(none() + 3), fn a, b -> a + b end)} end)
    :ok
  end

  def last(list), do: Enum.min_max(list)

  def again(list) do
    {:again, Enum.min_by(list, &never/1)}
  rescue
    error in Enum.EmptyError -> reraise(error, __STACKTRACE__)
  end

  def never(value) do
    IO.puts("called with a value")
    value
  end

  def never(first, _second) do
    IO.puts("called with two values")
    first
  end

  defp seen(fun) do
    IO.inspect(fun.())
  rescue
    error in Enum.EmptyError ->
      IO.puts(Exception.message(error))
      show(__STACKTRACE__)
  end

  defp monitored(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {_, stack}} -> show(stack)
      {:DOWN, ^reference, :process, ^pid, _} -> IO.puts("no stack")
    end

    Process.flag(:trap_exit, true)
    linked = spawn_link(fun)

    receive do
      {:EXIT, ^linked, {_, stack}} -> show(stack)
      {:EXIT, ^linked, _} -> IO.puts("no stack")
    end
  end

  # A native stack ends at the function that catches.
  defp show([]), do: IO.puts("end")

  defp show([{EmptyStack, name, 0, _} | _])
       when name in [:lists, :ranges, :streams, :fallbacks, :randoms],
       do: IO.puts("end")

  # The arguments of a call could be a stream, which cannot be inspected yet.
  defp show([{module, name, arity, location} | rest]) when is_integer(arity) do
    IO.inspect({module, name, arity, location})
    show(rest)
  end

  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp dates, do: Enum.map(empty(), fn _ -> ~D[2026-01-01] end)
end
