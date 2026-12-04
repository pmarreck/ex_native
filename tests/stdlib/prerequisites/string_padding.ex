defmodule NativeStringPaddingContract do
  def main do
    texts = ["", "x", "abc", "é", "é", "👩🏽‍💻", <<255, ?a>>]
    counts = [0, 1, 2, 3, 4, 7, 16]
    paddings = [" ", "xy", "éµ", "👩🏽‍💻→", ["x", "ab"], [""], ["", "→", ""], [<<255>>, "é"]]

    for text <- texts, count <- counts do
      IO.inspect({hex(String.pad_leading(text, count)), hex(String.pad_trailing(text, count))})

      for padding <- paddings do
        IO.inspect({
          hex(String.pad_leading(text, count, padding)),
          hex(String.pad_trailing(text, count, padding))
        })
      end
    end

    IO.inspect(observe(:leading, "a", 0, ["x", 42]))
    IO.inspect(observe(:trailing, "a", 2, ["x", 42]))
    IO.inspect(observe(:leading, "a", 3, ["x", 42]))
    IO.inspect(observe(:trailing, "a", 2, [:bad]))
    IO.inspect(observe(:leading, "", 1, ["x" | :tail]))
    IO.inspect(observe(:trailing, "", 2, ["x" | :tail]))
    IO.inspect(observe(:leading, "x", 0, ""))
    IO.inspect(observe(:trailing, "x", 0, []))
    IO.inspect(observe(:leading, "a", -1, ["x"]))
    IO.inspect(observe(:trailing, [:a], 2, ["x"]))
    IO.inspect(observe(:leading, "a", 1, :bad))
    :ok
  end

  defp hex(value), do: Base.encode16(value)

  defp observe(direction, text, count, padding) do
    value = case direction do
      :leading -> String.pad_leading(text, count, padding)
      :trailing -> String.pad_trailing(text, count, padding)
    end
    {:ok, hex(value)}
  rescue
    error in ArgumentError -> {ArgumentError, Exception.message(error)}
    FunctionClauseError -> :function_clause
  end
end
