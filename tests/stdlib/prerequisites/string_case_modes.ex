defmodule NativeStringCaseModesContract do
  def main do
    for byte <- :lists.seq(0, 255) do
      check(<<byte>>)
    end

    for codepoint <- :lists.seq(0x0370, 0x03FF) do
      check(<<codepoint::utf8>>)
    end

    for codepoint <- :lists.seq(0x1F00, 0x1FFF) do
      check(<<codepoint::utf8>>)
    end

    for text <- [
          "", "ABC abc", "Straße ﬀ ﬃ", "İIıi", "İ", "Ị̇", "Í̇", "ΟΣ", "ΟΣΑ",
          "ΟΣ̇", "ΟΣ̇Α", "ΣΟΣ", "ABCΣ", "Σ.", "ΑΣ'Α", <<65, 0xFF, 105, 0x80, 0xCE, 0xA3>>
        ] do
      check(text)
    end

    IO.inspect({String.upcase("Straße"), String.downcase("İΟΣ")})
    IO.inspect({String.upcase("", :unsupported), String.downcase("", 17)})
    IO.inspect(bad_upcase())
    IO.inspect(bad_downcase())
    for text <- ["", "x", "Σ", "i", "i̇", "ßΣ", <<255>>, <<255, 97>>],
        mode <- [:unsupported, 17] do
      IO.inspect(invalid_capitalize(text, mode), binaries: :as_binaries)
    end
    :ok
  end

  defp check(text) do
    for mode <- [:default, :ascii, :greek, :turkic] do
      IO.inspect(
        {mode, String.upcase(text, mode), String.downcase(text, mode), String.capitalize(text, mode)},
        binaries: :as_binaries,
        width: :infinity
      )
    end
  end

  defp bad_upcase do
    String.upcase("x", :unsupported)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp bad_downcase do
    String.downcase("x", 17)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp invalid_capitalize(text, mode) do
    String.capitalize(text, mode)
  rescue
    FunctionClauseError -> :function_clause
  end
end
