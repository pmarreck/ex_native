defmodule TypedCollections do
  defp append_operand(label, value) do
    IO.puts(label)
    value
  end

  defp list_operations do
    original = System.argv()

    rows =
      append_operand("append left", [["north", "south"], [], ["west"]]) ++
        append_operand("append right", ["east"])

    IO.puts(Enum.join(List.flatten(rows), " "))
    IO.puts(([] ++ original) === original)
    IO.puts((original ++ []) === original)
    IO.puts(List.flatten([[], [[], []]]) === [])
    IO.puts(List.flatten([1, [2, [:three]], {:keep, [4]}]) === [1, 2, :three, {:keep, [4]}])

    branch = if original === [], do: ["empty"], else: original
    IO.puts(Enum.join(List.flatten([[], [branch ++ ["last"]]]), " "))
  end

  def main do
    IO.puts(tuple_size({}))
    IO.puts(tuple_size({"only"}))
    IO.puts(elem({:ok, "payload", 25}, 1))
    IO.puts(elem(List.first([{:ok, 42}, {:error, "bad"}], {:fallback, "none"}), 1))
    IO.puts(elem(List.first([], {:fallback, "none"}), 1))
    IO.puts(List.first([], :missing))
    IO.puts(List.first(["first", 9], mark_default()))
    IO.puts(List.first([]))
    IO.puts(List.first(System.argv(), "no arguments"))
    IO.puts(length(["first", 9, :other]))
    IO.puts(length([]))
    IO.puts(length(System.argv()))
    list_operations()
  end

  defp mark_default do
    IO.puts("evaluate default")
    :fallback
  end
end
