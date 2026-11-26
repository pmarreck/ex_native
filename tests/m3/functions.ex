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
    arguments = System.argv()
    value = case arguments do
      ["shape", tag, first, second] -> composite({tag, first}, second)
      ["independent", tag, left, label, right, word] -> independent({tag, left}, {label, right}, word)
      ["conditional", tag, left, right] -> conditional({tag, left}, {"second", right})
      ["queued", name | words] -> queued(words, name)
      ["many", word] -> many(word)
      ["compound", message, count] -> compound(message, byte_size(count))
      [name, word] -> only(name, word)
      _ -> only(List.first(arguments, "absent"), "café")
    end
    IO.puts(value)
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
  defp only("away", ""), do: "empty for away"
  defp only(same, same) when byte_size(same) > 4, do: same

  defp composite({tag, same}, same) when byte_size(tag) > 1 or byte_size(same) > 6, do: same

  defp independent({"first", left}, {"second", right}, tag)
       when byte_size(right) > 1 and byte_size(left) <= 3 and byte_size(tag) == 1,
       do: left <> right

  defp conditional({"first", left}, {"second", right})
       when not (byte_size(right) == 0 and byte_size(left) > 1),
       do: left <> right

  defp queued([head], head) when binary_part(head, 0, 1) == "!" or byte_size(head) > 3, do: head

  defp compound(message, count) when is_binary(message) and byte_size(message) > 5 and count > 0,
    do: message

  defp compound(message, count) when (count > 12 or byte_size(message) > 10) and count >= 0,
    do: message

  defp compound(message, count) when binary_part(message, count, 1) == "!" or (count > 9 and count > 20),
    do: message

  for value <- 0..10 do
    word = Integer.to_string(value)
    defp many(unquote(word)), do: unquote(word)
  end
end
