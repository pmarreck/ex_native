# Anonymous functions, the bindings they capture, captures by name, and
# functions passed to functions.
defmodule EvalCase.Functions do
  def run do
    offset = 10
    add = fn x -> x + offset end
    pick = fn
      {:left, value} -> value
      {:right, value} -> -value
    end

    double = &double/1
    remote = &EvalCase.Functions.triple/1
    {add.(1), pick.({:left, 3}), pick.({:right, 3}), double.(4), remote.(5), map([1, 2, 3], double), map([1, 2], fn x -> {x} end), is_function(add, 1)}
  end

  def triple(x), do: x * 3

  defp double(x), do: x * 2

  defp map([], _), do: []
  defp map([h | t], f), do: [f.(h) | map(t, f)]
end

# The template tokenizer passes the remaining binary between private
# scanners. A call per byte must not consume a stack frame per byte.
defmodule EvalCase.TailScanner do
  def run do
    input = :binary.copy("ab", 4096)
    {scan(input, 0), scan("ab?", 0), guarded("")}
  end

  defp scan(<<>>, n), do: {:done, n}
  defp scan(<<head, rest::binary>>, n) do
    next = n + 1
    case head do
      ?a -> second(rest, next)
      _ -> {:unexpected, n}
    end
  end

  defp second(<<head, rest::binary>>, n) do
    cond do
      head == ?b -> scan(rest, n + 1)
      true -> {:unexpected, n}
    end
  end

  defp guarded(value) do
    second(value, 0)
  catch
    :error, :function_clause -> :caught
  end
end
