defmodule NestedMyersContract do
  def main do
    IO.inspect(List.myers_difference(argument(:left, []), argument(:right, [1, 2]), callback()))
    IO.inspect(List.myers_difference([1, 2], [1, 2], fn _, _ -> :erlang.error(:must_not_run) end))

    IO.inspect(List.myers_difference([0, 1, 2], [2, 1, 0], fn a, b ->
      IO.inspect({:no_script, a, b})
      nil
    end))

    IO.inspect(List.myers_difference([0, 1, 0], [2, 1, 2], fn a, b ->
      IO.inspect({:nested, a, b})
      case rem(a + b, 2) do
        0 -> [del: [a], ins: [b]]
        1 -> nil
      end
    end))

    IO.inspect(List.myers_difference([0, 1], [2, 3], fn _a, _b -> [] end))
    IO.inspect(List.myers_difference(["a", "db", "c"], ["a", "bc"], &text_diff/2))
    IO.inspect(List.myers_difference([1, 1.0], [1.0, 1], fn a, b ->
      IO.inspect({:numeric, a, b})
      nil
    end))
    failure()
  end

  defp argument(label, list) do
    IO.inspect({:argument, label})
    list
  end

  defp callback do
    IO.puts("construct callback")
    fn _, _ -> :erlang.error(:must_not_run) end
  end

  defp text_diff("db", "bc"), do: [del: "d", eq: "b", ins: "c"]
  defp text_diff(_left, _right), do: nil

  defp failure do
    List.myers_difference([1, 2], [3, 4], fn a, b ->
      IO.inspect({:failure, a, b})
      :erlang.error(ArgumentError.exception("diff callback"))
    end)
  rescue
    error in ArgumentError -> IO.puts(Exception.message(error))
  end
end
