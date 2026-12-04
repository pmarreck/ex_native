defmodule NativeStringCharacterTraitsContract do
  def main do
    for byte <- %Range{first: 0, last: 255, step: 1}, do: show(<<byte>>)

    points = [
      0x7F, 0x80, 0x85, 0x9F, 0xA0, 0x300, 0xD7FF, 0xE000,
      0xFDD0, 0xFFFD, 0xFFFE, 0xFFFF, 0x10000, 0x1FFFE, 0x10FFFF
    ]
    for point <- points, do: show(<<point::utf8>>)

    for text <- [
          "", "à", "\r\n\0\e", "👩🏽‍💻", <<65, 0, 66, 255, 67>>,
          <<0xE2, 0x82, 0xAC, 0xE2, 0x82, ?a>>, <<0xED, 0xA0, 0x80>>,
          <<0xC2, 0x85, 255, 0xC2, 0xA0>>, <<255, 254, 65, 0>>,
          <<"é", 0, "é", 0xF0, 0x9F, 0x92>>, <<239, 191, 191, "x">>
        ] do
      show(text)
      IO.inspect(String.printable?(text, 100_000_000_000_000_000_000))
    end

    IO.inspect(String.chunk("", :unknown))
    IO.inspect(reject_trait("x", :unknown))
    IO.inspect(reject_limit("x", -1))
    IO.inspect(reject_limit("", -100_000_000_000_000_000_000))
    IO.inspect(reject_limit("x", :unknown))
    IO.inspect(reject_limit("x", 1.0))
    IO.inspect(reject_limit(<<1::1>>, 0))
    :ok
  end

  defp show(text) do
    IO.inspect({
      Base.encode16(text),
      String.printable?(text),
      String.printable?(text, :infinity),
      String.printable?(text, 0),
      String.printable?(text, 1),
      String.printable?(text, 2),
      encode_chunks(String.chunk(text, :valid)),
      encode_chunks(String.chunk(text, :printable))
    })
  end

  defp encode_chunks(chunks), do: Enum.map(chunks, &Base.encode16/1)

  defp reject_trait(text, trait) do
    String.chunk(text, trait)
  rescue
    FunctionClauseError -> :function_clause
  end

  defp reject_limit(text, limit) do
    String.printable?(text, limit)
  rescue
    FunctionClauseError -> :function_clause
  end
end
