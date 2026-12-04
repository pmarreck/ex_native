defmodule NativeUnicodeCharlistGraphemeContract do
  def main do
    for encoded <- System.argv() do
      chars = String.to_charlist(:binary.decode_hex(encoded))
      IO.inspect(cluster(chars), charlists: :as_lists)
    end

    for chars <- [
          [],
          [65],
          [0xD800],
          [0xD800, 0x0301, 65],
          [0xD7FF, 0x0301, 65],
          [0x10FFFF, 0x0301, 65],
          [-1],
          [-1, 65],
          [0x110000],
          [0x110000, 65],
          [1_180_591_620_717_411_303_424],
          [65, -1],
          [65, -1, 66],
          [0, -1, 65],
          [13, -1],
          [13, 10, -1],
          [0x0600, -1],
          [0x0600, 0x0600, -1],
          [0x1F469, 0x200D, -1],
          [65, 0x0301, -1],
          [0x1100, 0x1161, -1]
        ] do
      IO.inspect(cluster(chars), charlists: :as_lists)
    end
  end

  defp cluster(chars) do
    :unicode_util.gc(chars)
  catch
    :error, reason -> {:raised, reason}
  end
end
