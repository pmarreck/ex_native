defmodule BinaryReplaceContract do
  def main do
    raw_matches()
    raw_callbacks()
    messages()
    strings()
  end

  def deprecated_option do
    IO.inspect(String.replace("abab", "b", "[]", insert_replaced: 1))
    IO.inspect(String.replace("abab", "b", "[]", insert_replaced: [1, 1], global: false))
    IO.inspect(String.replace("abab", "b", "[]", insert_replaced: 1, global: nil))
  end

  defp raw_matches do
    IO.inspect(:binary.replace("abab", "ab", "X"))
    IO.inspect(:binary.replace("ababa", ["a", "ab", "aba"], "X", [:global]))

    pattern = :binary.compile_pattern(["d", "b"])
    IO.inspect(:binary.replace("abcde", pattern, "[-]", [:global, {:insert_replaced, [2, 1, 1]}]))
    IO.inspect(:binary.replace("abc", "b", "!", [{:insert_replaced, 1}]))
    IO.inspect(:binary.replace("ababab", "ab", "X", [:global, {:scope, {4, -2}}]))
    IO.inspect(:binary.replace("abcabc", "a", "X", [{:scope, {:bad, :shape}}, {:scope, {3, 1}}]))
    IO.inspect(:binary.replace("abcabc", "bc", "X", [:global, {:scope, {0, 2}}]))
    IO.inspect(:binary.replace("aa", "a", "[]", [{:insert_replaced, 0}, {:insert_replaced, 2}]))
    IO.inspect(:binary.replace(<<0, 255, 0>>, <<0>>, <<>>, [:global]))
    IO.inspect(:binary.replace("a", "z", "X", [{:insert_replaced, true}]))
  end

  defp raw_callbacks do
    IO.inspect(:binary.replace("bdab", ["a", "b", "d"], &wrapped/1, [:global, {:insert_replaced, :ignored}]))
    reason(fn -> :binary.replace("bdab", ["a", "b", "d"], &throw_at_b/1, [:global]) end)
    reason(fn -> :binary.replace("bdab", ["a", "b", "d"], &invalid_at_b/1, [:global]) end)
    reason(fn -> :binary.replace("abc", "z", "X", [{:insert_replaced, 2}]) end)
    reason(fn -> :binary.replace("abc", "a", "X", [:global | :invalid]) end)
  end

  defp messages do
    message(fn -> :binary.replace(:bad_subject, :bad_pattern, :bad_replacement) end)
    message(fn -> :binary.replace("a", "", "X") end)
    message(fn -> :binary.replace("a", [], "X", []) end)
    message(fn -> :binary.replace("a", ["a", ""], "X", []) end)
    message(fn -> :binary.replace("a", "a", fn -> "" end, []) end)
    message(fn -> :binary.replace("a", "a", "X", [:bad_option]) end)
    message(fn -> :binary.replace("a", "z", "X", [{:insert_replaced, 2}]) end)
    message(fn -> :binary.replace("a", "a", "X", [{:insert_replaced, true}]) end)
    message(fn -> :binary.replace("a", "a", fn _ -> throw(:badopt) end) end)
    message(fn -> :binary.replace("a", "a", fn _ -> throw(:badopt) end, []) end)
  end

  defp strings do
    IO.inspect(String.replace("abab", "ab", "X"))
    IO.inspect(String.replace("abab", "ab", "X", global: false))
    IO.inspect(String.replace("abab", "ab", "X", global: nil))
    IO.inspect(String.replace("a\u0300z", "", "-"))
    IO.inspect(String.replace(<<97, 255, 98, 255>>, "", "-"))
    IO.inspect(String.replace("abcd", [], "-"))
    IO.inspect(String.replace("", "", "-"))
    IO.inspect(String.replace("abcabc", ["b", "c"], &wrapped/1))
    IO.inspect(String.replace("a\u0300z", "", fn "" -> [0x20AC] end))
    IO.inspect(String.replace(<<97, 255, 98>>, "", fn "" -> [0x20AC] end))
    IO.inspect(String.replace("a", "", fn "" -> [93] end, global: false))
    reason(fn -> String.replace("abcab", "b", &throw_at_b/1) end)

    regex = Regex.compile!("[[:digit:]]+")
    IO.inspect(String.replace("x12 y23", regex, "__"))
    IO.inspect(String.replace("x12 y23", regex, "__", global: false))
    IO.inspect(String.replace("x12 y23", regex, "__", global: nil))
    letters = Regex.compile!("[ab]")
    IO.inspect(String.replace("ababa", letters, &wrapped/1))
    reason(fn -> String.replace("ababa", letters, &invalid_at_b/1) end)
    reason(fn -> String.replace("ababa", letters, &throw_at_b/1) end)
  end

  defp wrapped(hit) do
    IO.puts(hit)
    [91, [hit], 93]
  end

  defp throw_at_b(hit) do
    IO.puts(hit)
    case hit do
      "b" -> throw(:sentinel)
      _ -> hit
    end
  end

  defp invalid_at_b(hit) do
    IO.puts(hit)
    case hit do
      "b" -> :invalid
      _ -> hit
    end
  end

  defp reason(fun) do
    IO.inspect({:ok, fun.()})
  catch
    kind, reason -> IO.inspect({kind, reason})
  end

  defp message(fun) do
    IO.inspect({:ok, fun.()})
  rescue
    error in ArgumentError -> IO.inspect(Exception.message(error))
  end
end
