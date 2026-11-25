# Halton from elixir-snippets at ce9b5b5.
defmodule Halton do
  # Emits a stream of tuples of {numerator, denominator} fractions
  # because I hate floats
  def sequence(b) do
    Stream.resource(
      fn -> {0, 1} end,
      fn {n, d} ->
        {n, d} = compute_next_halton_term(n, d, b)
        {[_fraction = {n, d}], {n, d}}
      end,
      fn x -> x end
    )
  end

  defp compute_next_halton_term(n, d, b) do
    x = d - n
    if x == 1 do
      {1, d * b}
    else
      y = div(d, b)
      y = find_y(y, b, x)
      n = (b + 1) * y - x
      {n, d}
    end
  end

  defp find_y(y, b, x) do
    if x <= y do
      find_y(div(y, b), b, x)
    else
      y
    end
  end
end

defmodule NativeResourceStream do
  def main do
    case System.argv() do
      ["halton", base, count] ->
        Halton.sequence(String.to_integer(base))
        |> Enum.take(String.to_integer(count))
        |> Enum.each(fn {numerator, denominator} ->
          IO.puts(numerator)
          IO.puts(denominator)
        end)
      ["take", phase, bound] ->
        stream = traced(phase)
        IO.puts("constructed")
        stream |> Enum.take(String.to_integer(bound)) |> Enum.each(&IO.puts/1)
      ["fetch", phase, bound] ->
        stream = traced(phase)
        IO.puts("constructed")
        case Enum.fetch(stream, String.to_integer(bound)) do
          {:ok, item} -> IO.puts(item)
          :error -> IO.puts("missing")
        end
      ["layouts"] ->
        stream = Stream.resource(fn -> :first end, fn
          :first -> {[42], 2}
          value when is_integer(value) -> {:halt, value}
        end, &IO.puts/1)
        IO.puts(is_function(stream))
        {:arity, arity} = :erlang.fun_info(stream, :arity)
        IO.puts(arity)
        IO.puts(Enum.take(stream, 4) === [42])
    end
  end

  defp traced(phase) do
    Stream.resource(
      fn ->
        IO.puts("start")
        if phase === "start", do: raise("start failed"), else: 0
      end,
      fn state ->
        IO.puts("next")
        IO.puts(state)
        cond do
          (phase === "next" or phase === "both") and state === 1 -> raise("next failed")
          phase === "invalid" and state === 1 -> {:invalid, 99}
          state === 0 -> {[], 1}
          state === 1 -> {[10, 11], 2}
          state === 2 -> {[20], 3}
          true -> {:halt, 99}
        end
      end,
      fn state ->
        IO.puts("cleanup")
        IO.puts(state)
        if phase === "after" or phase === "both", do: raise("cleanup failed"), else: :ok
      end
    )
  end
end
