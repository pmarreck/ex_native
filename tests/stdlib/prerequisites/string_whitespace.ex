defmodule NativeStringWhitespaceContract do
  def main do
    for byte <- :lists.seq(0, 255) do
      check(<<byte>>)
      check(<<byte, 97, byte, 98, byte>>)
    end

    for codepoint <- [
          0x0084, 0x0085, 0x0086, 0x009F, 0x00A0, 0x00A1, 0x167F, 0x1680, 0x1681,
          0x180E, 0x1FFF, 0x2000, 0x2001, 0x2002, 0x2003, 0x2004, 0x2005, 0x2006,
          0x2007, 0x2008, 0x2009, 0x200A, 0x200B, 0x2027, 0x2028, 0x2029, 0x202A,
          0x202E, 0x202F, 0x2030, 0x205E, 0x205F, 0x2060, 0x2FFF, 0x3000, 0x3001, 0xFEFF
        ] do
      separator = <<codepoint::utf8>>
      check(separator)
      check(<<separator::binary, ?a, separator::binary, ?b, separator::binary>>)
    end

    check("")
    check("\r\n\t λ 💻 é \r\n")
    check(<<32, 0xED, 0xA0, 0x80, 32, 0xC0, 0xAF, 32>>)
    check(<<32, 0xF4, 0x90, 0x80, 0x80, 32, 0xE2, 0x80>>)

    for text <- ["", "aaaaa", "abababa", "λλaλλ", <<255, 97, 255>>, "\r\ntext\r\n"],
        pattern <- ["", "a", "aa", "ab", "λ", <<255>>, "\r\n"] do
      show({
        trim(text, pattern, :both),
        trim(text, pattern, :leading),
        trim(text, pattern, :trailing)
      })
    end

    :ok
  end

  defp check(text) do
    show({
      String.trim(text),
      String.trim_leading(text),
      String.trim_trailing(text),
      String.split(text),
      String.codepoints(text)
    })
  end

  defp trim(text, pattern, side) do
    case side do
      :both -> String.trim(text, pattern)
      :leading -> String.trim_leading(text, pattern)
      :trailing -> String.trim_trailing(text, pattern)
    end
  rescue
    error in ArgumentError -> {ArgumentError, Exception.message(error)}
  end

  defp show(result), do: IO.inspect(result, binaries: :as_binaries, width: :infinity)
end
