defmodule ExNativeGraphemeClip do
  def clip(text, limit) when is_binary(text) and is_integer(limit) do
    bytes = prefix_bytes(text, limit, 0)
    binary_part(text, 0, bytes)
  end

  def main do
    case System.argv() do
      ["raw"] -> IO.puts(clip(<<255, ?A>>, 1) === <<255>>)
      [limit, text] -> IO.puts(clip(text, String.to_integer(limit)))
      _ -> IO.puts(clip("á👩‍🔬Z", 2))
    end
  end

  defp prefix_bytes(_text, remaining, bytes) when remaining <= 0, do: bytes

  defp prefix_bytes(text, remaining, bytes) do
    case String.next_grapheme_size(text) do
      {width, rest} -> prefix_bytes(rest, remaining - 1, bytes + width)
      nil -> bytes
    end
  end
end
