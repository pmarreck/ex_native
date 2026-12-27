defmodule StreamShown do
  # What a %Stream{} prints: its first source, and one function for each stage.
  def main do
    direct()
    amounts()
    joined()
    held()
    wrapped()
    IO.puts("done")
  end

  # With processes, a frame keeps the arguments of a call that no clause takes.
  def actor do
    main()
    framed(Stream.take(Stream.map([1, 2], fn x -> x + 1 end), 2))
    framed(Stream.uniq(Stream.dedup([1, 1])))
    framed(Stream.cycle([1, 2]))
    framed([1, 2])
    counted(Stream.map([1], fn x -> x end))
    unrelated(Stream.map([1, 2], fn x -> x + 1 end))
    IO.puts("done")
  end

  def direct do
    show(Stream.map([1, 2], fn x -> x + 1 end))
    show(Stream.map(Stream.filter([1, 2], fn x -> x > 1 end), fn x -> x + 1 end))
    show(Stream.each(%{a: 1}, fn _ -> :ok end))
    show(Stream.map(1..3, fn x -> x end))
    show(Stream.with_index(["a", "b"]))
    show(Stream.scan([1, 1], 0, fn a, b -> a + b end))
    show(Stream.map(Stream.iterate(1, fn x -> x + 1 end), fn x -> x end))
    show(Stream.map([1], &Integer.to_string/1))
    show(Stream.map([], fn x -> x end))
    show(Stream.map(~c"text", fn x -> x end))
    show(Stream.dedup([1, 1]))
    show(Stream.uniq(Stream.dedup([1, 1])))
  end

  def amounts do
    for n <- [0, 1, 2] do
      base = Stream.map([1, 2, 3], fn x -> x end)
      show(Stream.take(base, n))
      show(Stream.take_every(base, n))
      show(Stream.drop(base, n))
      show(Stream.drop_every(base, n))
      show(Stream.map_every(base, n, fn x -> x end))
      show(Stream.drop_every([1, 2], n))
      show(Stream.map(Stream.drop_every(base, n), fn x -> x end))
      show(Stream.map(Stream.take(base, n), fn x -> x end))
      show(Stream.take_every(Stream.drop_every([1, 2], n), n))
    end
  end

  def joined do
    for n <- [1, 2, 3] do
      show(choose(n))
      show(Stream.map(choose(n), fn x -> x end))
    end
  end

  def choose(1), do: [1, 2]
  def choose(2), do: Stream.map([3], fn x -> x end)
  def choose(3), do: Stream.take(Stream.filter([4], fn x -> x > 1 end), 1)

  def held do
    stream = Stream.map([1], fn x -> x end)
    show({:a, [s: stream], %{key: stream}})
    IO.puts(plain(inspect(stream, limit: 1)))
  end

  def framed(value) do
    only_atom(value)
  rescue
    FunctionClauseError ->
      [first, second | _] = __STACKTRACE__
      show(first)
      show(second)
  end

  def counted(value) do
    only_atom(value)
  rescue
    FunctionClauseError -> IO.inspect(length(__STACKTRACE__) > 1)
  end

  # Here no frame holds the stream.
  def unrelated(stream) do
    show(Enum.to_list(stream))
    String.to_integer("x")
  rescue
    ArgumentError ->
      [{module, function, arguments, _} | _] = __STACKTRACE__
      show({module, function, arguments})
  end

  def only_atom(x) when is_atom(x), do: x

  # With no room at all, every line breaks where it can, whatever the length of
  # a function's text is.
  def wrapped do
    stream = Stream.map(Stream.filter([1, 2], fn x -> x > 1 end), fn x -> x + 1 end)
    IO.puts(plain(inspect(stream, pretty: true, width: 1)))
    IO.puts(plain(inspect({:a, [s: stream]}, pretty: true, width: 1)))
  end

  # These streams do not keep their source, so the compiler refuses to print
  # them. Each is an entry of its own, which has to fail.
  def refused_every, do: show(Stream.chunk_every([1, 2, 3], 2))
  def refused_by, do: show(Stream.chunk_by([1, 2, 3], fn x -> x > 1 end))
  def refused_below, do: show(Stream.map(Stream.chunk_every([1, 2, 3], 2), fn x -> x end))
  def refused_inside, do: show({:held, [Stream.take(Stream.chunk_every([1, 2, 3], 2), 1)]})
  def refused_either, do: show(either(System.argv()))
  def refused_frame, do: framed(Stream.chunk_every([1, 2, 3], 2))

  def either([]), do: Stream.dedup([[1], [1]])
  def either(_), do: Stream.chunk_every([1, 2, 3], 2)

  def show(value), do: IO.puts(plain(inspect(value, width: :infinity)))

  # Elixir names the function of its library with numbers that depend on the
  # compiler. The arity remains.
  def plain(text) do
    [first | rest] = String.split(text, "#Function<")
    Enum.join([first | Enum.map(rest, &arity/1)], "#Function<")
  end

  defp arity(text) do
    [inside, after_it] = String.split(text, ">", parts: 2)

    case String.split(inside, "/") do
      [_, named | _] -> String.first(named) <> ">" <> after_it
      _ -> inside <> ">" <> after_it
    end
  end
end
