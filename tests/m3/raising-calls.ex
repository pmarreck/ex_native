# A call to a function whose body always raises raises too, as a raise in
# place does: the code that would use its result never runs, so it needs no
# type. elem/2 on options() below would otherwise be rejected, because a
# case whose clauses all raise has only a placeholder type.
defmodule NativeRaisingCalls do
  def main do
    try do
      IO.inspect(elem(options(), 0))
    rescue
      error in RuntimeError -> IO.puts(Exception.message(error))
    end

    IO.inspect(double(1))
    IO.inspect(safely(fn -> double(-1) end))
  end

  # Nothing stores the key, so only the raising clause is reachable.
  defp options do
    case Process.get(:native_raising_calls) do
      nil -> raise "no options"
      options -> options
    end
  end

  defp double(n) when n > 0, do: n * 2
  defp double(n), do: fail!(n)

  defp fail!(n), do: raise(ArgumentError, "bad #{n}")

  defp safely(fun) do
    try do
      fun.()
    rescue
      error in ArgumentError -> {:error, Exception.message(error)}
    end
  end
end
