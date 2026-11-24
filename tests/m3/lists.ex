defmodule NativeListPatterns do
  def main do
    IO.puts(arguments(System.argv()))
    IO.puts(fields([{:ok, 7}, {:ok, 8}]))
    IO.puts(fields([{:ok, 9}]))
    IO.puts(ends([42]))

    tail = ["c", "d"]
    joined = [observed("a"), observed("b") | observed_tail(tail)]
    IO.puts(joined === ["a", "b", "c", "d"] and tail === ["c", "d"])
    IO.puts([7 | empty_tail()] === [7])

    previous = "old"
    updated = [previous = "new" | observed_tail([previous])]
    IO.puts(updated === ["new", "old"] and previous === "new")

    [:prefix | argument_tail] = [:prefix | System.argv()]
    IO.puts(argument_tail === System.argv())

    widened = [observed("prefix") | observed_tail([1, 2])]
    IO.puts(widened === ["prefix", 1, 2])

    selected = if List.first(System.argv()) === "a", do: [1, 2], else: ["typed"]
    [:prefix | selected_tail] = [:prefix | selected]
    IO.puts(selected_tail === selected)
  end

  def access do
    arguments = System.argv()

    value =
      case List.first(arguments) do
        "mixed" -> ["typed list", :tail]
        "nonlist" -> :not_a_list
        _ -> arguments
      end

    case value do
      list when hd(list) === "match" -> IO.puts("matched head")
      _ -> IO.puts("guard fallthrough")
    end

    try do
      IO.puts(hd(value))
      IO.puts(length(tl(value)))
    rescue
      ArgumentError -> IO.puts("not a nonempty list")
    end

    list_width(<<1, ?A>>)
    list_width(<<2, ?A>>)
  end

  def access_error do
    arguments = System.argv()
    if List.first(arguments) === "head", do: hd(tl(arguments)), else: tl(arguments)
  end

  defp list_width(packet) do
    case packet do
      <<width, data::binary-size(width)>> -> IO.puts(<<data::binary-size(hd([width]))>>)
      _ -> IO.puts("wrong width")
    end
  end

  defp arguments([]), do: "empty"
  defp arguments(["literal"]), do: "literal"
  defp arguments([same, same]), do: "repeated"

  defp arguments([head | tail]) do
    IO.puts(head)
    Enum.join(tail, "|")
  end

  defp fields([{:ok, _}, {:ok, number}]), do: number
  defp fields([{:ok, number} | rest]), do: elem(List.first(rest, {:ok, number}), 1)

  defp ends([only | []]), do: only
  defp ends(_), do: :unexpected

  defp observed(value) do
    IO.puts(value)
    value
  end

  defp observed_tail(value) do
    IO.puts("tail")
    value
  end

  defp empty_tail do
    IO.puts("empty tail")
    []
  end
end
