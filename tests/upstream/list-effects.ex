defmodule NativeListEffects do
  def main do
    input = System.argv()
    list = if List.first(input) == "missing", do: :bad, else: input

    try do
      IO.puts(List.last(list, fallback()))
    rescue
      FunctionClauseError -> IO.puts("FunctionClauseError")
    end

    IO.puts(if List.flatten([[1, [], [2]]], [[], 3]) === [1, 2, [], 3], do: :ok, else: :fail)
  end

  defp fallback do
    IO.puts("evaluated fallback")
    "empty"
  end
end
