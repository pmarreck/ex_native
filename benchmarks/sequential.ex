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
