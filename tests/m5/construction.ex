defmodule NativeBitConstruction do
  @large 0x123456789ABCDEF0123456789
  @wide <<1::1, @large::little-101, -@large::big-79>>

  def main do
    scan_checks()
    text = List.first(System.argv(), "AB")
    width = byte_size(text) + 5
    number = identity(-73)
    packet = <<1::1, number::little-size(width), text::binary, 0::2>>
    <<1::1, decoded::little-signed-size(^width), rest::binary-size(byte_size(^text)), 0::2>> = packet
    IO.puts(decoded)
    IO.puts(rest)

    wide = identity(@large)
    built = <<1::1, wide::little-101, -wide::big-79>>
    IO.puts(built === @wide)
    IO.puts(<<wide::0>> === <<>>)
    IO.puts(<<text::binary-size(0)>> === <<>>)
    buffer_prefixes(text)
  end

  defp buffer_prefixes(text) do
    shared = for _ <- [0], into: "", do: text
    saved = binary_part(shared, 0, byte_size(text))
    extended = shared <> "!"
    partial = <<shared::binary, 5::3>>

    IO.puts(shared === text and saved === text)
    IO.puts(extended === text <> "!")
    IO.puts(partial === <<text::binary, 5::3>>)

    temporary = (for _ <- [0], into: "", do: text) <> "!"
    IO.puts(temporary === extended)

    unit_checked =
      try do
        <<identity("A")::binary-unit(16)>>
      rescue
        ArgumentError -> :checked
      end
    IO.puts(unit_checked === :checked)
  end

  def negative do
    <<value()::size(size(-1))>>
  end

  def short do
    bytes = List.first(System.argv(), "A")
    <<bytes::binary-size(3)>>
  end

  def invalid_unit do
    bits = identity(<<3::2>>)
    <<bits::binary>>
  end

  defp identity(value), do: value

  defp value do
    IO.puts("value")
    65
  end

  defp size(value) do
    IO.puts("size")
    value
  end
  defp scan_checks do
    original = :binary.copy("AB", 3)
    built = append_scan(20, original)
    expected = for n <- 20..1//-1, into: original, do: <<n::16>>
    if built != expected or original != "ABABAB", do: raise("append alias changed")
    if repack(original, <<>>) != :binary.copy(<<0, 65, 0, 66>>, 3), do: raise("input and output reuse")
    for n <- 0..32 do
      packet = :binary.copy(<<1::16, -2::signed-little-16>>, n)
      <<_::3, unaligned::binary-size(byte_size(^packet)), _::5>> = <<7::3, packet::binary, 0::5>>
      if scan(packet, 0) != -n or scan(unaligned, 0) != -n, do: raise("scan result")
      if scan(packet, 9223372036854775807) != 9223372036854775807 - n, do: raise("wide scan result")
      if packet != :binary.copy(<<1::16, -2::signed-little-16>>, n), do: raise("input changed")
    end
    heap = binary_part(:binary.copy(<<1, 2, 3>>, 2), 0, 3)
    <<_::3, unaligned::binary-size(3), _::5>> = <<7::3, heap::binary, 0::5>>
    for source <- [<<1, 2, 3>>, heap, unaligned] do
      if saved(source, []) != [<<3>>, <<2, 3>>, <<1, 2, 3>>], do: raise("escaped tails")
    end
    if guarded(<<1, 2, 3>>, 0) != 26, do: raise("tail guard")
    if sized(<<1, 2, 3, 4, 5>>, 0) != 3, do: raise("sized slice")
    for bad <- [<<1>>, <<1, 2>>, <<1, 2, 3>>, <<1::16, -2::signed-little-16, 0>>] do
      result = try do
        scan(bad, 0)
        :unexpected
      rescue
        FunctionClauseError -> :rejected
      end
      if result != :rejected, do: raise("truncated record accepted")
    end
  end

  defp append_scan(0, packet), do: packet
  defp append_scan(n, packet), do: append_scan(n - 1, <<packet::binary, n::16>>)
  defp repack(<<>>, output), do: output
  defp repack(<<head, tail::binary>>, output), do: repack(tail, <<output::binary, head::16>>)

  defp scan(<<>>, sum), do: sum
  defp scan(<<a::16, b::signed-little-16, tail::binary>>, sum), do: scan(tail, sum + a + b)
  defp saved(<<>>, snapshots), do: snapshots
  defp saved(<<_, tail::binary>> = original, snapshots), do: saved(tail, [original | snapshots])
  defp guarded(<<>>, sum), do: sum
  defp guarded(<<a, tail::binary>>, sum) when byte_size(tail) > 1, do: guarded(tail, sum + a)
  defp guarded(<<a, tail::binary>>, sum), do: guarded(tail, sum + a + 10)
  defp sized(<<>>, sum), do: sum
  defp sized(<<a>>, sum), do: sum + a
  defp sized(<<a, middle::binary-size(1), _::binary>>, sum), do: sized(middle, sum + a)
end
