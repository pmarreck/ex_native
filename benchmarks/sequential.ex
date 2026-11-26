defmodule ExNativeBenchmarkMath do
  def main do
    [warmup, limit] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(count_primes(warmup))
    IO.puts(count_primes(limit))
  end

  @spec count_primes(integer()) :: integer()
  defp count_primes(limit) do
    Enum.reduce(2..limit//1, 0, fn candidate, count ->
      if prime?(candidate, 2), do: count + 1, else: count
    end)
  end

  @spec prime?(integer(), integer()) :: atom()
  defp prime?(candidate, divisor) when divisor * divisor > candidate, do: true

  defp prime?(candidate, divisor) do
    if rem(candidate, divisor) == 0, do: false, else: prime?(candidate, divisor + 1)
  end
end

defmodule ExNativeBenchmarkBinaryPatterns do
  def append do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(append_rounds(warmup, 0))
    IO.puts(append_rounds(rounds, 0))
  end

  defp append_rounds(0, checksum), do: checksum
  defp append_rounds(n, checksum) do
    packet = build(32768, <<>>)
    append_rounds(n - 1, checksum + consume(packet, 0))
  end
  defp build(0, packet), do: packet
  defp build(n, packet), do: build(n - 1, <<packet::binary, n::16>>)
  defp consume(<<>>, sum), do: sum
  defp consume(<<value::16, tail::binary>>, sum), do: consume(tail, sum + value)

  def literals do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    packet = :binary.copy(<<"AB", 3, "CD", 7>>, 128)
    IO.puts(literal_rounds(warmup, packet, 0))
    IO.puts(literal_rounds(rounds, packet, 0))
  end
  defp literal_rounds(0, _, sum), do: sum
  defp literal_rounds(n, packet, sum), do: literal_rounds(n - 1, packet, sum + tags(packet, 0))
  defp tags(<<>>, sum), do: sum
  defp tags(<<"AB", value, tail::binary>>, sum), do: tags(tail, sum + value)
  defp tags(<<"CD", value, tail::binary>>, sum), do: tags(tail, sum + value + 4)

  def unaligned do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    packet = :binary.copy(<<100::16, 131::16, 8::16>>, 128)
    <<_::3, view::binary-size(byte_size(^packet)), _::5>> = <<7::3, packet::binary, 0::5>>
    IO.puts(scan(warmup, view, 0))
    IO.puts(scan(rounds, view, 0))
  end
  defp scan(0, _, sum), do: sum
  defp scan(n, packet, sum), do: scan(n - 1, packet, sum + decode(packet, 0))
  defp decode(<<>>, sum), do: sum
  defp decode(<<a::16, b::16, c::16, tail::binary>>, sum), do: decode(tail, sum + a + b + c)
end

defmodule ExNativeBenchmarkGeometry do
  def main do
    [warmup, points] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(distance_bits(warmup))
    IO.puts(distance_bits(points))
  end

  @spec distance_bits(integer()) :: integer()
  defp distance_bits(points) do
    distance = sum_distances(points, 0.0)
    <<bits::64>> = <<distance::float-64>>
    bits
  end

  @spec sum_distances(integer(), float()) :: float()
  defp sum_distances(0, total), do: total

  defp sum_distances(index, total) do
    x = (rem(index, 1021) - 510) * 0.125
    y = (rem(index, 257) - 128) * 0.25
    sum_distances(index - 1, total + :math.sqrt(x * x + y * y))
  end
end

defmodule ExNativeBenchmarkBinary do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    packet = String.duplicate("café\tλ123\r\n", 128)
    IO.puts(assemble(warmup, packet, 0))
    IO.puts(assemble(rounds, packet, 0))
  end

  def decode_records do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    packet = :binary.copy(<<100::16, 131::16, 8::16>>, 128)
    IO.puts(scan_rounds(warmup, packet, 0))
    IO.puts(scan_rounds(rounds, packet, 0))
  end

  @spec scan_rounds(integer(), binary(), integer()) :: integer()
  defp scan_rounds(0, _, checksum), do: checksum

  defp scan_rounds(rounds, packet, checksum) do
    scan_rounds(rounds - 1, packet, checksum + decode(packet, 0))
  end

  @spec decode(binary(), integer()) :: integer()
  defp decode(<<>>, checksum), do: checksum

  defp decode(<<id::16, quantity::16, flags::16, rest::binary>>, checksum) do
    decode(rest, checksum + id + quantity + flags)
  end

  @spec assemble(integer(), binary(), integer()) :: integer()
  defp assemble(0, _, checksum), do: checksum

  defp assemble(rounds, packet, checksum) do
    rendered =
      packet
      |> String.split("\r\n", trim: true)
      |> Enum.map(&String.replace_prefix(&1, "café", "CAFÉ"))
      |> Enum.join("|")

    <<first, second, _::binary>> = rendered
    assemble(rounds - 1, packet, checksum + byte_size(rendered) + first + second)
  end
end
