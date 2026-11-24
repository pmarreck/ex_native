defmodule NativeCase do
  def main do
    IO.puts(select(subject(), "pin"))
    IO.puts(guarded(0))
    IO.puts(guarded(1))
    IO.puts(guarded(-1))
    IO.puts(tuple_match({:tag, "pin", "value"}, "pin"))
    IO.puts(tuple_match({:tag, "repeat", "repeat"}, "pin"))
    IO.puts(tuple_match({:tag, "left", "right"}, "pin"))
    IO.puts(signed_zero(-0.0))
    IO.puts(signed_zero(0.0))
  end

  def missing do
    IO.puts("before")

    case identity(:miss) do
      :hit -> "unexpected"
    end
  end

  def segment do
    case identity("A") do
      <<byte::8>> -> IO.puts(byte)
    end
  end

  def ambiguous_map do
    subject = if List.first(System.argv(), :empty) === :empty, do: %{value: 1}, else: %{value: "tag"}
    case subject do
      %{value: value} -> IO.puts(value)
    end
  end

  defp subject do
    IO.puts("subject")
    List.first(System.argv(), :empty)
  end

  defp select(value, expected) do
    case value do
      "literal" -> "matched binary literal"
      ^expected -> "matched pin"
      :empty -> "empty"
      word when word === "guard" -> "guarded"
      word -> word
    end
  end

  defp guarded(value) do
    case value do
      number when div(1, number) > 0 -> "positive"
      0 -> "zero"
      _ -> "guard fallthrough"
    end
  end

  defp tuple_match(value, expected) do
    case value do
      {:tag, ^expected, tail} -> tail
      {:tag, key, key} -> "repeated variable"
      {:tag, _, _} -> "tuple fallthrough"
    end
  end

  defp signed_zero(value) do
    case value do
      -0.0 -> "negative zero"
      +0.0 -> "positive zero"
      _ -> "nonzero"
    end
  end

  defp identity(value), do: value
end
