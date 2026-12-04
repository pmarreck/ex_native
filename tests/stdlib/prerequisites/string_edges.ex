defmodule NativeStringEdgesContract do
  def main do
    texts = ["", "aaa", "xyxyx", "abcab", "λλaλλ", "é", "👩‍💻👩‍💻", <<255, 1, 255, 1, 255>>]
    patterns = ["a", "aa", "xy", "ab", "λ", "́", "💻", <<255>>, <<1, 255>>]
    replacements = ["", "a", "口", <<128>>]

    for text <- texts, match <- patterns, replacement <- replacements do
      print({
        hex(String.replace_leading(text, match, replacement)),
        hex(String.replace_trailing(text, match, replacement)),
        hex(String.replace_suffix(text, match, replacement)),
        hex(String.replace_prefix(text, match, replacement))
      })
    end

    for text <- texts, replacement <- replacements do
      print({
        hex(String.replace_suffix(text, "", replacement)),
        hex(String.replace_prefix(text, "", replacement))
      })
    end

    print(empty_leading())
    print(empty_trailing())
    print(invalid_leading())
    print(invalid_trailing())
    print(invalid_suffix())
    :ok
  end

  def bare, do: IO.write(String.replace_trailing("abababab", "ab", "→"))
  defp hex(value), do: Base.encode16(value)
  defp print(value), do: IO.inspect(value)

  defp empty_leading do
    String.replace_leading("abc", "", "x")
  rescue
    error in ArgumentError -> {ArgumentError, Exception.message(error)}
  end

  defp empty_trailing do
    String.replace_trailing("abc", "", "x")
  rescue
    error in ArgumentError -> {ArgumentError, Exception.message(error)}
  end

  defp invalid_leading do
    apply(String, :replace_leading, [<<1::1>>, "a", "x"])
  rescue
    FunctionClauseError -> :function_clause
  end

  defp invalid_trailing do
    apply(String, :replace_trailing, ["a", [97], "x"])
  rescue
    FunctionClauseError -> :function_clause
  end

  defp invalid_suffix do
    apply(String, :replace_suffix, ["a", "a", :invalid])
  rescue
    FunctionClauseError -> :function_clause
  end
end
