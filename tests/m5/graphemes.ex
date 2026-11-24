defmodule NativeGraphemes do
  def main do
    input = List.first(System.argv(), "e\u0301")
    IO.puts(String.length(input))
    IO.puts(byte_size(input))

    samples = ["", <<0>>, "\r\n", "é", "e\u0301", "👩🏽‍🚒", "🇺🇸🇨",
               <<0xE2, 0x82>>, <<0xFF, 0x61, 0xCC, 0x81>>, "\u0915\u094D\u0937"]

    for sample <- samples do
      IO.puts(String.length(sample))
    end

    :ok
  end

  def big do
    IO.puts(String.length("a\r\n") + 9223372036854775808)
  end
end
