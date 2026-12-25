# Plug.Router.Utils compiles these four markers once and reuses them for
# every segment. Matches are byte offsets, including for UTF-8 paths.
defmodule EvalCase.BinaryPattern do
  def run do
    markers = ["\\:", "\\*", ":", "*"]
    {tag, ref} = compiled = :binary.compile_pattern(markers)
    single = :binary.compile_pattern(["aba"])
    [
      {tag, is_reference(ref), elem(single, 0), elem(:binary.compile_pattern("x"), 0)},
      {compiled === compiled, compiled === :binary.compile_pattern(markers)},
      :binary.matches("clear", compiled),
      :binary.matches(":id", compiled),
      :binary.matches("\\:id\\*x", compiled),
      :binary.matches("é:*", compiled),
      :binary.match("é::", ":"),
      :binary.match("plain", <<255>>),
      :binary.match(<<0, 255>>, <<255>>),
      :binary.matches("ababa", single),
      :binary.matches("aaaaa", ["a", "aaa", "aa"]),
      :binary.matches("aaaaa", ["aa", "aaa", "a"]),
      :binary.matches("ba", ["baa", "a"]),
      :binary.matches(<<255, 0, 128>>, [<<255, 0>>, <<0, 128>>]),
      :binary.matches("", ":"),
      :binary.matches("aaa", ["a", "a"]),
      invalid([]), invalid([""]), invalid(""), invalid([:x]), invalid(<<1::1>>),
      invalid(["x" | "tail"]), bad_match(:atom, compiled), bad_match("x", {:bm, ref}),
      bad_match("x", {:ac, "forged"}), bad_match("x", [""])
    ]
  end

  defp invalid(pattern) do
    :binary.compile_pattern(pattern)
  catch
    kind, reason -> {kind, reason}
  end

  defp bad_match(subject, pattern) do
    :binary.matches(subject, pattern)
  catch
    kind, reason -> {kind, reason}
  end
end

defmodule EvalCase.Replace do
  def run do
    [
      String.replace("title body title", "title", "", global: false),
      String.replace("é/é", "é", "z", global: true),
      String.replace("ababa", ["a", "ab"], "!"),
      String.replace("ababa", ["a", "ab"], "!", global: false),
      String.replace("aa", "a", "b", global: false, global: true),
      String.replace("aa", "a", "b", global: nil),
      String.replace("aa", "b", "c", global: false),
      String.replace("aéx", ~r/[a-z]/, "!", global: false)
    ]
  end
end
