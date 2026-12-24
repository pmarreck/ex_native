defmodule BinaryReplaceContract do
  def main do
    raw_matches()
    raw_callbacks()
    messages()
    strings()
    searches()
    search_errors()
  end

  # Every way to search for all matches, with every combination of a few sources, patterns
  # and scopes.
  defp searches do
    for source <- sources(), pattern <- patterns() do
      IO.inspect({source, pattern, scoped(source, pattern)}, limit: :infinity)
      inserted = :binary.replace(source, pattern, "[]", [:global, {:insert_replaced, 1}])
      called = :binary.replace(source, pattern, fn match -> match <> match end, [:global])
      IO.inspect({inserted, called, String.replace(source, pattern, "-")})
    end
  end

  defp scoped(source, pattern) do
    compiled = :binary.compile_pattern(pattern)
    size = byte_size(source)
    scopes = [{0, size}, {1, size - 1}, {size, -size}, {div(size, 2), 1}, {0, 0}]

    for {offset, length} <- scopes, offset <= size, offset + length >= 0, offset + length <= size do
      scope = {:scope, {offset, length}}

      {:binary.matches(source, pattern, [scope]),
       :binary.split(source, compiled, [:global, scope]), :binary.split(source, pattern, [scope]),
       :binary.split(source, pattern, [:global, :trim, scope]),
       :binary.split(source, pattern, [scope, :trim_all, :global]),
       :binary.replace(source, compiled, "<>", [:global, scope]),
       :binary.replace(source, pattern, "", [scope])}
    end
  end

  defp search_errors do
    for subject <- ["abc", 1, <<1::3>>],
        pattern <- ["b", "", ["a", ""], ["a", 1], []],
        options <- [[], [:x], [{:scope, {2, 5}}], [:global, {:scope, {2, 5}}]] do
      IO.inspect({subject, pattern, options})
      IO.puts(failure(fn -> :binary.match(subject, pattern, options) end))
      IO.puts(failure(fn -> :binary.matches(subject, pattern, options) end))
      IO.puts(failure(fn -> :binary.split(subject, pattern, options) end))
      IO.puts(failure(fn -> :binary.replace(subject, pattern, "-", options) end))
    end

    IO.puts(failure(fn -> :binary.match("abc", "") end))
    IO.puts(failure(fn -> :binary.matches("abc", ["a", ""]) end))
    IO.puts(failure(fn -> :binary.split("abc", []) end))
    IO.puts(failure(fn -> String.replace("abc", ["a", ""], "x") end))
  end

  defp failure(work) do
    inspect(work.())
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  # One is part of another binary, and one is made in steps.
  defp sources do
    <<_, part::binary-size(6), _::binary>> = "xabcabcab"
    steps = Enum.reduce(1..5, "", &(&2 <> <<?a + rem(&1 * &1, 3)>>))
    ["", "a", "ab", "aaaaa", "abcabc", "cabbac\0é", part, steps]
  end

  defp patterns do
    ["a", "ab", "aa", "abc", "é", ["a", "ab"], ["c", "bc", "abc"], ["b", "a", "c"], ["z"]]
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
