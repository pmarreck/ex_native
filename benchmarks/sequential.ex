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

defmodule ExNativeBenchmarkLists do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(rounds_of(warmup, 0))
    IO.puts(rounds_of(rounds, 0))
  end

  defp rounds_of(0, checksum), do: checksum

  defp rounds_of(n, checksum) do
    numbers = Enum.map(1..2000, & &1)
    scaled = Enum.map(numbers, &(&1 * 3 + rem(n, 7)))
    kept = Enum.filter(scaled, &(rem(&1, 2) == 0))
    total = Enum.reduce(kept, 0, &(&1 + &2))
    joined = kept ++ Enum.reverse(kept)
    doubled = for value <- joined, rem(value, 3) != 0, do: value * 2
    nested = List.flatten([doubled, [numbers], [[kept]]])
    rounds_of(n - 1, checksum + total + length(joined) + length(nested) + weigh(kept, 0))
  end

  defp weigh([], sum), do: sum
  defp weigh([head | tail], sum), do: weigh(tail, sum + rem(head, 11))
end

defmodule ExNativeBenchmarkMaps do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(run(warmup, tree(), 0))
    IO.puts(run(rounds, tree(), 0))
  end

  defp leaf, do: %{count: 0, sum: 0}
  defp level(child), do: %{left: child, right: child}
  defp tree, do: level(level(level(leaf())))

  defp run(0, tree, checksum), do: checksum + tree.left.right.left.count + tree.right.left.right.sum

  defp run(n, tree, checksum) do
    left = tree.left
    middle = left.right
    cell = middle.left
    cell = %{cell | count: cell.count + 1}
    cell = %{cell | sum: cell.sum + rem(n, 7) + tree.right.left.right.count}
    middle = %{middle | left: cell}
    left = %{left | right: middle}
    other = tree.right.left
    other = %{other | right: %{other.right | count: other.right.count + 2}}
    tree = %{%{tree | left: left} | right: %{tree.right | left: other}}
    run(n - 1, tree, checksum + rem(tree.left.right.left.sum, 13))
  end
end

defmodule ExNativeBenchmarkListOps do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(rounds_of(warmup, 0))
    IO.puts(rounds_of(rounds, 0))
  end

  defp rounds_of(0, checksum), do: checksum

  defp rounds_of(n, checksum) do
    values = Enum.map(1..1500, &rem(&1 * 7919 + n, 1009))
    sorted = Enum.sort(values)
    unique = Enum.uniq(values)
    rounds_of(n - 1, checksum + Enum.sum(sorted) + Enum.count(unique) + hd(sorted) + Enum.count(Enum.to_list(values)))
  end

  def keysort do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    input = for i <- 1..64_000, do: {rem(73 * i + 11, 257), i}
    IO.puts(keysort_rounds(warmup, input, 0))
    IO.puts(keysort_rounds(rounds, input, 0))
  end

  defp keysort_rounds(0, _input, total), do: total
  defp keysort_rounds(left, input, total) do
    checksum =
      input
      |> List.keysort(0)
      |> Enum.reduce(0, fn {key, index}, acc -> rem(acc * 33 + 257 * key + index, 1_000_000_007) end)

    keysort_rounds(left - 1, input, rem(total + checksum, 1_000_000_007))
  end
end

defmodule ExNativeBenchmarkEnumerable.Range do
  defstruct [:range]
end

defimpl Enumerable, for: ExNativeBenchmarkEnumerable.Range do
  def count(%{range: range}), do: Enumerable.count(range)
  def member?(%{range: range}, value), do: Enumerable.member?(range, value)
  def slice(%{range: range}), do: Enumerable.slice(range)
  def reduce(%{range: range}, command, reducer), do: Enumerable.reduce(range, command, reducer)
end

defmodule ExNativeBenchmarkEnumerable do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(checksum(warmup))
    IO.puts(checksum(rounds))
  end

  defp checksum(rounds) do
    Enum.reduce(1..rounds, 0, fn first, total ->
      range = first..(first + 63)//3
      custom = %ExNativeBenchmarkEnumerable.Range{range: range}
      digest(digest(total, callbacks(range, first)), callbacks(custom, first))
    end)
  end

  defp callbacks(source, first) do
    {:ok, 22} = Enumerable.count(source)
    {:ok, true} = Enumerable.member?(source, first + 6)
    {:ok, false} = Enumerable.member?(source, first + 7)
    {:ok, 22, slicer} = Enumerable.slice(source)
    [a, b, c] = slicer.(1, 3, 2)
    {:done, sum} = Enumerable.reduce(source, {:cont, 0}, fn x, acc -> {:cont, x + acc} end)
    a + b + c + sum + 22
  end

  defp digest(acc, value), do: rem(acc * 33 + value, 1_000_000_007)
end

defmodule ExNativeBenchmarkDeepMaps do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(run(warmup, tree(), 0))
    IO.puts(run(rounds, tree(), 0))
  end

  defp cell, do: %{count: 0, sum: 0}
  defp level(child), do: %{left: child, right: child}
  defp tree, do: level(level(level(cell())))

  defp run(0, tree, checksum), do: checksum + tree.left.right.left.count + tree.right.left.right.sum

  defp run(n, tree, checksum) do
    tree = update_in(tree.left.right.left.count, &(&1 + 1))
    tree = update_in(tree.left.right.left.sum, &(&1 + rem(n, 7)))
    tree = put_in(tree.right.left.right.count, n)
    tree = update_in(tree.right.left.right.sum, &(&1 + tree.left.right.left.count))
    run(n - 1, tree, checksum + rem(tree.left.right.left.sum, 13))
  end
end

defmodule ExNativeBenchmarkIntegers do
  import Bitwise

  def main do
    [warmup, limit] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(collatz_total(warmup, 1, 0) + mix(warmup, 1, 0))
    IO.puts(collatz_total(limit, 1, 0) + mix(limit * 40, 1, 0))
  end

  # Total steps of the Collatz walks from 1 through limit.
  defp collatz_total(limit, n, total) when n > limit, do: total
  defp collatz_total(limit, n, total), do: collatz_total(limit, n + 1, total + steps(n, 0))

  defp steps(1, count), do: count
  defp steps(n, count) when rem(n, 2) == 0, do: steps(div(n, 2), count + 1)
  defp steps(n, count), do: steps(3 * n + 1, count + 1)

  # A linear congruential generator folded with shifts and masks.
  defp mix(0, state, sum), do: sum + state
  defp mix(count, state, sum) do
    next = band(state * 1_103_515_245 + 12_345, 0x7FFFFFFF)
    folded = bxor(next, bsr(next, 7)) + band(bsl(next, 3), 0xFFFF) + rem(next, 97) - div(next, 1_000_003)
    mix(count - 1, next, sum + folded)
  end
end

defmodule ExNativeBenchmarkTrig do
  def main do
    [warmup, points] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(sum_bits(warmup))
    IO.puts(sum_bits(points))
  end

  defp sum_bits(points) do
    total = waves(points, 0.0)
    <<bits::64>> = <<total::float-64>>
    bits
  end

  defp waves(0, total), do: total

  defp waves(index, total) do
    angle = index * 0.0007
    waves(index - 1, total + :math.sin(angle) * :math.cos(angle * 0.5) + :math.sqrt(angle + 1.0) - :math.exp(-angle * 0.001))
  end
end

defmodule ExNativeBenchmarkBigMaps do
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(run(warmup, 0))
    IO.puts(run(rounds, 0))
  end

  defp run(0, checksum), do: checksum

  defp run(n, checksum) do
    numbers = fill_numbers(%{}, 600, n)
    words = fill_words(%{}, 300, n)
    run(n - 1, checksum + read_numbers(numbers, 600, 0) + read_words(words, 300, 0))
  end

  defp fill_numbers(map, 0, _salt), do: map
  defp fill_numbers(map, k, salt), do: fill_numbers(Map.put(map, k * 4096, k + salt), k - 1, salt)

  defp fill_words(map, 0, _salt), do: map
  defp fill_words(map, k, salt), do: fill_words(Map.put(map, "key-" <> Integer.to_string(k), k * salt), k - 1, salt)

  defp read_numbers(_map, 0, sum), do: sum
  defp read_numbers(map, k, sum), do: read_numbers(map, k - 1, sum + Map.get(map, k * 4096, 0))

  defp read_words(_map, 0, sum), do: sum
  defp read_words(map, k, sum), do: read_words(map, k - 1, sum + Map.get(map, "key-" <> Integer.to_string(k), 0))
end

defmodule ExNativeBenchmarkMapReads do
  # Maps that no code updates: built from literals, read by key and iterated.
  def main do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(rounds_of(warmup, 0))
    IO.puts(rounds_of(rounds, 0))
  end

  defp rounds_of(0, checksum), do: checksum
  defp rounds_of(n, checksum), do: rounds_of(n - 1, checksum + inner(n, 400, 0))

  defp inner(_n, 0, acc), do: acc

  defp inner(n, i, acc) do
    small = %{a: n, b: i, c: n + i, d: 4}
    medium = %{1 => n, 2 => i, 3 => 3, 4 => 4, 5 => 5, 6 => 6, 7 => 7, 8 => 8, 9 => 9, 10 => 10, 11 => 11, 12 => i}
    looked = Map.get(medium, rem(i, 12) + 1, 0) + Map.get(medium, 13, 7) + small.a + small.c
    summed = Enum.reduce(medium, 0, fn {key, value}, total -> total + key * value end)
    inner(n, i - 1, acc + looked + summed + Enum.reduce(small, 0, fn {_, value}, total -> total + value end))
  end
end

defmodule ExNativeBenchmarkSort do
  @size 1_000_000

  def ints, do: run(fn seed -> random(@size, seed, []) end)
  def binaries, do: run(fn seed -> Enum.map(random(@size, seed, []), &Integer.to_string/1) end)
  def sorted, do: run(fn seed -> Enum.map(1..@size, &(&1 + seed)) end)
  def reversed, do: run(fn seed -> Enum.reverse(Enum.map(1..@size, &(&1 + seed))) end)

  defp run(make) do
    [warmup, rounds] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(rounds_of(make, warmup, 0))
    IO.puts(rounds_of(make, rounds, 0))
  end

  defp rounds_of(_make, 0, checksum), do: checksum

  defp rounds_of(make, n, checksum) do
    sorted = Enum.sort(make.(n))
    rounds_of(make, n - 1, checksum + ordered(sorted, 1, 0))
  end

  defp random(0, _x, acc), do: acc
  defp random(n, x, acc), do: random(n - 1, rem(x * 1_103_515_245 + 12_345, 2_147_483_648), [x | acc])

  defp ordered([], _index, acc), do: acc
  defp ordered([head | tail], index, acc), do: ordered(tail, index + 1, acc + rem(index * weight(head), 1_000_003))

  defp weight(value) when is_integer(value), do: value
  defp weight(<<first, _::binary>> = value), do: byte_size(value) + first
end
