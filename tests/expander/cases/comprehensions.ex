# Comprehensions: generators with patterns and guards, filters, the into,
# uniq and reduce options, the into: [] Elixir adds when the value is used,
# and comprehensions in statement position, which collect nothing.
defmodule ExpanderCase.Comprehensions do
  def bytes(data), do: for(<<(<<x>> <- data)>>, do: x * 2)
  def packets(data), do: for(<<n, body::binary-size(n) <- data>>, do: body)
  def filtered(tag, data), do: for(<<^tag, id::4, flags::4 <- data>>, flags > 0, do: id)

  def collected(list) do
    for {key, value} when is_atom(key) <- list, value > 0, do: {key, value}
  end

  def nested(xs, ys) do
    for x <- xs, y <- ys, x != y do
      {x, y}
    end
  end

  def options(list) do
    {for(x <- list, into: "", do: x), for(x <- list, uniq: true, do: x)}
  end

  def reduced(list) do
    for x <- list, reduce: 0 do
      acc when acc > 100 -> acc
      acc -> acc + x
    end
  end

  def statements(list) do
    for x <- list, do: send(self(), x)
    _ = for x <- list, uniq: true, do: send(self(), x)
    for x <- list, uniq: false, do: send(self(), x)
    :ok
  end

  def scoped(list) do
    x = :outer
    for x <- list, do: x
    # z, defined by the enumerable, is not readable in the body.
    {x, for(y <- (z = list), do: y)}
  end

  # The body reads the x from before the comprehension, not the one its
  # enumerable binds.
  def shadowed(list) do
    x = list
    for y <- (x = [1 | list]), do: {x, y}
  end
end
