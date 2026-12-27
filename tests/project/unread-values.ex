defmodule UnreadValues do
  # Each value below is made, and only its tag is read. What makes it can have
  # an effect or fail, which has to happen all the same, and in this order.
  def main do
    {data, count} = data()
    IO.puts(tag(plain(data, count)))
    IO.puts(tag(plain(data, count + 1)))
    IO.puts(tag(effects(data, count)))
    IO.puts(tag(effects(data, count + 1)))
    failing(fn -> tag(first(data, count)) end)
    failing(fn -> tag(first(data, count + 1)) end)
    failing(fn -> tag(third(data, count)) end)
    failing(fn -> tag(number(data, count)) end)
    IO.puts(tag(passed_on(data, count)))
    IO.puts(tag(passed_on(data, count + 1)))
    # The parts are as they were.
    IO.inspect(data)
    IO.puts(byte_size(elem(data, 0)))
  end

  def data do
    count = length(System.argv())
    {{String.duplicate("text", 10), [count, count + 1], {"a", ["b"]}}, count}
  end

  # Parts of the data, in values with several layouts.
  def plain(data, 0), do: {:left, elem(data, 1), {:held, elem(data, 2)}}
  def plain(data, 1), do: {:right, elem(data, 2), {:kept, elem(data, 0)}}
  def plain(_, _), do: :none

  def effects(data, 0), do: {:left, shown(elem(data, 1)), {:held, shown(elem(data, 0))}}
  def effects(data, 1), do: {:right, shown(elem(data, 0)), {:kept, shown(elem(data, 2))}}
  def effects(_, _), do: :none

  def first(data, 0), do: {:left, hd(tl(tl(elem(data, 1)))), shown("not reached")}
  def first(data, 1), do: {:right, shown("before"), hd(elem(data, 1) -- elem(data, 1))}
  def first(_, _), do: :none

  def third(data, 0), do: {:left, shown("before"), elem(elem(data, 2), 2 + length(System.argv()))}
  def third(data, _), do: {:right, elem(data, 1), ""}

  def number(data, 0), do: {:left, String.to_integer(elem(data, 0)), shown("not reached")}
  def number(data, _), do: {:right, elem(data, 0), ""}

  # One value takes the content of another.
  def passed_on(data, count) do
    case plain(data, count) do
      {:left, list, _} -> {:first, list}
      {:right, pair, _} -> {:second, pair}
      _ -> :third
    end
  end

  def tag(value) do
    case value do
      {:left, _, _} -> "left"
      {:right, _, _} -> "right"
      {:first, _} -> "first"
      {:second, _} -> "second"
      _ -> "none"
    end
  end

  def shown(value) do
    IO.inspect(value)
    value
  end

  def failing(fun) do
    IO.puts(fun.())
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
