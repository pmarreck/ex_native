defmodule NativeApplyProbe do
  def main do
    case System.argv() do
      ["missing"] -> IO.puts(apply(&Integer.to_string/1, []))
      ["extra"] -> IO.puts(apply(&Integer.to_string/1, Enum.reverse([21, 3])))
      ["candidate"] -> invoke_candidate()
      ["invalid"] -> invoke_candidate()
      ["one"] -> select_apply()
      ["two"] -> select_apply()
      ["text"] -> select_list()
      ["number"] -> select_list()
      ["range"] -> IO.puts(Enum.join(for(n <- Range.new(4, 0, -2), do: n), ","))
      ["zero-step"] -> Range.new(2, 5, 0)
      ["float-step"] -> Range.new(2, 5, 1.5)
      ["bytes"] -> concatenate()
      ["nonbinary"] -> concatenate()
      [] ->
        IO.puts(apply(&empty/0, []))
        IO.puts(apply(&Integer.to_string/1, Enum.reverse([13])))
        amount = get_number()
        add = fn value -> value + amount end
        IO.puts(apply(add, Enum.reverse([20])))
        IO.puts(apply(&one/1, Enum.reverse([4])))
    end
  end

  defp invoke_candidate do
    candidate = if System.argv() == ["invalid"], do: "not callable", else: &empty/0
    IO.puts(candidate.())
  end

  defp select_apply do
    function = if System.argv() == ["one"], do: &one/1, else: &two/2
    args = if System.argv() == ["one"], do: [4], else: [5, 6]
    IO.puts(apply(function, args))
  end

  defp select_list do
    args = if System.argv() == ["text"], do: ["text"], else: [12]
    IO.puts(apply(&identity/1, args))
  end

  defp concatenate do
    value = if System.argv() == ["nonbinary"], do: :nonbinary, else: "bytes"
    IO.puts(value <> "!")
  end

  defp get_number, do: 7
  def empty, do: "empty"
  def one(value), do: value + 1
  def two(left, right), do: left + right
  def identity(value), do: value
end
