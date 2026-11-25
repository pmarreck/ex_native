defmodule NativeFunctionClauses do
  def main do
    IO.puts(select(List.first(System.argv(), "default"), "match"))
    IO.puts(same("same", "same"))
    IO.puts(same("left", "right"))
    IO.puts(guarded(1))
    IO.puts(guarded(0))
    IO.puts(guarded(-1))
    IO.puts(decode("AB"))
    IO.puts(decode("A"))
    IO.puts(decode_unaligned(<<1::1, "A", 7::3>>))
    IO.puts(decode_unaligned(<<1::1, "B", 7::3>>))
  end

  def missing do
    IO.puts("before")
    IO.puts(only(List.first(System.argv(), "absent"), "café"))
  end

  defp select("literal", _), do: "first clause"
  defp select(word, word), do: "repeated argument"
  defp select(word, _), do: word

  defp same(value, value), do: true
  defp same(_, _), do: false

  defp guarded(number) when div(1, number) > 0 when number === 0, do: "guard accepted"
  defp guarded(_), do: "guard fallthrough"

  defp decode(<<"A", byte>>), do: byte
  defp decode(_), do: :short

  defp decode_unaligned(<<1::1, "A", field::3>>), do: field
  defp decode_unaligned(_), do: :wrong_prefix

  defp only("present", message) when byte_size(message) > 0, do: message
end
