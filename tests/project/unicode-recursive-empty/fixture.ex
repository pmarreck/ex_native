defmodule NativeUnicodeRecursiveEmpty do
  def main do
    IO.inspect({:empty_charlist, classify([])})
    IO.inspect({:empty_nested, classify([[[]], []])})
    IO.inspect({:empty_pieces, classify([[], [<<>>], <<>>])})
    IO.inspect({:empty_binary, classify(<<>>)})
    IO.inspect({:present_charlist, classify([?a])})
    IO.inspect({:present_nested, classify([[?e], [0x301], []])})
    IO.inspect({:present_binary, classify("é")})
    IO.inspect({:present_improper, classify([?a | "é"])})
    IO.inspect({:malformed_binary, classify(<<255>>)})
    IO.puts("completed")
  end

  defp classify(chardata) do
    case :unicode_util.gc(chardata) do
      [] -> :empty
      {:error, _remainder} -> :malformed
      _ -> :present
    end
  end
end
