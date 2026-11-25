# Streaming Fibonacci from elixir-snippets at 8a41363.
defmodule Fib do

  def run_recursive(num) do
    run_recursive(num, 0, 1)
  end
  # FYI: tail call optimized
  def run_recursive(0, res, _), do: res
  def run_recursive(n, res, nxt) when n > 0 do
    run_recursive(n-1, nxt, res+nxt)
  end

  def run_enumerative(0), do: 0
  def run_enumerative(num) when num > 0 and is_integer(num) do
    {_, total} = Enum.reduce((1..num), {1,0}, fn(_, {a,b}) -> {a+b,a} end)
    total
  end

  def run_streaming(0), do: 0
  def run_streaming(num) when num > 0 and is_integer(num) do
    {:ok, {total, _}} = Stream.iterate({0, 1}, fn {a, b} -> {b, a+b} end) |> Enum.fetch(num)
    total
  end

end

defmodule NativeStreamIterate do
  def main do
    case System.argv() do
      ["fib" | numbers] -> Enum.each(numbers, fn n -> IO.puts(Fib.run_streaming(String.to_integer(n))) end)
      ["effects", count] ->
        stream = Stream.iterate(seed(), next_callback())
        IO.puts("constructed")
        IO.puts(is_function(stream))
        {:arity, arity} = :erlang.fun_info(stream, :arity)
        IO.puts(arity)
        IO.puts(Enum.take(stream, 0) === [])
        {:ok, initial} = Enum.fetch(stream, 0)
        IO.puts(initial)
        taken = Enum.take(stream, String.to_integer(count))
        IO.puts("taken")
        Enum.each(taken, &IO.puts/1)
        {:ok, item} = Enum.fetch(stream, 2)
        IO.puts(item)
      ["layouts"] ->
        stream = Stream.iterate(0, fn
          0 -> :started
          :started -> 1
          number when is_integer(number) -> number + 1
        end)
        IO.puts(Enum.take(stream, 5) === [0, :started, 1, 2, 3])
      ["negative", operation] ->
        stream = Stream.iterate(0, fn n ->
          IO.puts(n)
          if n === 2, do: raise("past boundary"), else: n + 1
        end)
        if operation === "take", do: Enum.take(stream, -1), else: Enum.fetch(stream, -1)
    end
  end

  defp seed do
    IO.puts("seed")
    10
  end

  defp next_callback do
    IO.puts("callback")
    fn n ->
      IO.puts("next")
      n + 1
    end
  end
end
