# A failed built-in is the first frame of its stacktrace, with its arguments.
defmodule BuiltinStack do
  def run do
    MixedStack.run()

    try do
      IO.puts(number("12"))
      IO.puts(number("x"))
    rescue
      e in ArgumentError -> report(e, top(__STACKTRACE__))
    end

    try do
      IO.puts(radix("zz", 10))
    rescue
      e in ArgumentError -> report(e, top(__STACKTRACE__))
    end

    try do
      IO.puts(digits(~c"4x"))
    rescue
      e in ArgumentError -> report(e, top(__STACKTRACE__))
    end

    try do
      IO.puts(first([1, 2]))
      IO.puts(first([]))
    rescue
      e in ArgumentError -> report(e, top(__STACKTRACE__))
    end

    try do
      IO.puts(length(rest([])))
    rescue
      e in ArgumentError -> report(e, top(__STACKTRACE__))
    end
  end

  defp number(text), do: 1 + String.to_integer(text)
  defp radix(text, base), do: 1 + :erlang.binary_to_integer(text, base)
  defp digits(text), do: 1 + List.to_integer(text)
  defp first(list), do: 1 + hd(list)
  defp rest(list), do: [0 | tl(list)]

  defp report(error, frames) do
    IO.puts(Exception.message(error))
    IO.inspect(frames)
  end

  defp top([{module, function, arguments, _}, {caller, name, arity, [_, {:line, line}]} | _]) do
    {{module, function, arguments}, {caller, name, arity, line}}
  end
end

# The same where a value can have several types.
defmodule MixedStack do
  def run do
    each([[1, 2], [], ["a"], [:b, {:c, 1}]])
    parse(["7", nil, "x", :b])
  end

  defp each([]), do: :ok

  defp each([list | rest]) do
    try do
      IO.inspect(hd(list))
      IO.inspect(tl(list))
    rescue
      e in ArgumentError -> report(e, __STACKTRACE__)
    end

    each(rest)
  end

  defp parse([]), do: :ok

  defp parse([text | rest]) do
    try do
      IO.inspect(String.to_integer(text))
    rescue
      e in ArgumentError -> report(e, __STACKTRACE__)
    end

    parse(rest)
  end

  defp report(error, [{module, function, arguments, _} | _]) do
    IO.puts(Exception.message(error))
    IO.inspect({module, function, arguments})
  end
end
