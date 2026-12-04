defmodule NativeStringUnicodeContract do
  def normalize_only, do: IO.puts(String.normalize("e\u0301", :nfc))

  def main do
    for form <- [:nfc, :nfd, :nfkc, :nfkd] do
      for binary <- ["", "mañana", "ṩ", "각", "①", "ﬁ", <<97, 255, 101, 204, 129, 254>>] do
        IO.inspect({form, String.normalize(binary, form)})
      end
    end

    IO.inspect(String.equivalent?("maña", "maña"))
    IO.inspect(String.equivalent?("é", "è"))
    IO.inspect(String.equivalent?(<<255, 101, 204, 129>>, <<255, 195, 169>>))
    IO.inspect(String.count("ababa", "aba"))
    IO.inspect(String.count("a::b,c;d", ["::", ",", ";"]))
    IO.inspect(String.count("a::b,c;d", :binary.compile_pattern(["::", ",", ";"])))
    IO.inspect(String.count("👩‍👩‍👧‍👦é", ""))
    IO.inspect(String.count("anything", []))
    IO.inspect(String.count("aba bab", Regex.compile!("a.", "u")))
    IO.inspect(String.split("::abc::def:gh:", [":", "::"]))
    IO.inspect(String.split("::abc::def:gh:", [":", "::"], parts: 2, trim: true))
    IO.inspect(String.split("::abc::def:gh:", [":", "::"], parts: 3, trim: true))
    compiled = :binary.compile_pattern([":", "::"])
    IO.inspect(String.split("::abc::def:gh:", compiled, trim: true))
    IO.inspect(String.split("::abc::def:gh:", compiled, parts: 2))
    IO.inspect(String.split("::abc::def:gh:", compiled, parts: 1, trim: true))
    IO.inspect(String.split("", [], trim: true))
    IO.inspect(String.split("", []))
    IO.inspect(invalid_split())
    IO.inspect(invalid_finite_split())
  end

  defp invalid_split do
    String.split("abc", ["", "a"])
  rescue
    error in ArgumentError -> Exception.message(error)
  end

  defp invalid_finite_split do
    String.split("abc", ["", "a"], parts: 3)
  rescue
    error in ArgumentError -> Exception.message(error)
  end
end
