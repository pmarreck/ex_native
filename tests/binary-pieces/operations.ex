defmodule NativeBinaryOperations do
  # Grows binaries out of older ones in a pseudo-random way, keeps all versions, and
  # reads them in every way that pattern matching has. A field can start in one
  # piece and end in another, and an old version must never change.

  def main do
    [rounds | seeds] = System.argv()
    rounds = String.to_integer(rounds)

    # Each append adds at most UNIT bytes.
    for seed <- seeds, unit <- [40, 900] do
      IO.puts("seed #{seed}, up to #{unit} bytes")
      run(String.to_integer(seed), rounds, unit, ["", "start"], 0)
    end

    :ok
  end

  defp run(_random, 0, _unit, versions, sum) do
    total = Enum.reduce(versions, sum, fn version, sum -> digest(version, sum) end)
    IO.puts("all #{length(versions)} versions: #{total}")
  end

  defp run(random, left, unit, versions, sum) do
    random = next(random)
    base = pick(versions, random)
    random = next(random)
    more = piece(random, unit)
    random = next(random)
    value = grow(rem(random, 10), base, more, pick(versions, random))
    random = next(random)
    seen = look(value, random)
    old = look(base, random)
    # A search puts all pieces together too.
    found = if rem(random, 7) == 1, do: search(value, div(random, 32)), else: "no search"
    IO.puts("#{left} #{byte_size(value)} #{seen} #{old} #{found}")
    versions = Enum.take([value | versions], 24)
    # Now and then all of a value is read, and what follows grows out of that.
    sum = if rem(random, 11) == 0, do: digest(value, sum), else: sum
    run(random, left - 1, unit, versions, sum)
  end

  defp strip(<<_, rest::binary>>, left) when left > 0, do: strip(rest, left - 1)
  defp strip(rest, _left), do: rest

  defp next(random), do: rem(random * 48_271 + 11, 2_147_483_647)

  defp pick(versions, random), do: Enum.at(versions, rem(div(random, 64), length(versions)))

  defp piece(random, unit) do
    size = rem(div(random, 128), unit) + 1
    text = String.duplicate(<<rem(random, 251), "é", 13, 10, "日本">>, div(size, 11) + 1)
    binary_part(text, 0, size)
  end

  defp grow(0, base, _more, _other) when byte_size(base) > 3 do
    <<_, rest::binary>> = base
    rest
  end

  defp grow(1, base, more, _other) when byte_size(base) > 8 do
    size = div(byte_size(base) * 2, 3)
    <<head::binary-size(size), _::binary>> = base
    head <> more
  end

  defp grow(2, base, more, other) when byte_size(other) < 20_000, do: base <> more <> other
  defp grow(3, base, more, _other), do: <<base::binary, 1, more::binary, 513::16, 7::little-32>>
  defp grow(4, base, more, _other), do: Enum.reduce(1..5, base, fn n, all -> all <> <<n>> <> more end)
  defp grow(5, base, more, _other), do: more <> base

  # What a loop leaves over, with something new at the end.
  defp grow(6, base, more, _other), do: strip(base, rem(byte_size(more), 7) + 1) <> more
  defp grow(7, base, _more, _other), do: strip(base, div(byte_size(base), 3))
  defp grow(_, base, more, _other), do: base <> more

  # A few reads at a pseudo-random place.
  defp look(value, random) do
    size = byte_size(value)

    if size < 24 do
      "short #{digest(value, 0)}"
    else
      at = rem(div(random, 32), size - 23)
      bits = rem(random, 8)
      <<_::binary-size(at), a::16, b::little-32, c::signed-24, d::binary-size(5), rest::binary>> = value
      <<_::binary-size(at), _::size(bits), e::13, f::little-48, g::binary-size(3), _::bitstring>> = value
      <<h::64, _::binary>> = value
      part = binary_part(value, at, min(size - at, 3000))
      <<_::binary-size(at), text::binary-size(9), _::binary>> = value
      last = :binary.last(value)
      # This puts all pieces of the value together, so most rounds go without it.
      same = rem(random, 7) != 0 or (value == binary_part(value, 0, size) and rest != value)
      "#{a} #{b} #{c} #{e} #{f} #{h} #{last} #{same} #{digest(d, 1)} #{digest(g, 2)} " <>
        "#{digest(part, 3)} #{byte_size(rest)} #{first_character(text)} #{prefix(value)} #{walk(rest, 0, 40)}"
    end
  end

  defp first_character(<<c::utf8, _::binary>>), do: c
  defp first_character(_), do: -1

  defp prefix("start" <> rest), do: "start then #{byte_size(rest)}"
  defp prefix(<<_, "é\r\n", rest::binary>>), do: "text then #{byte_size(rest)}"
  defp prefix(_), do: "other"

  defp search(value, random) when byte_size(value) > 8 do
    from = rem(random, byte_size(value) - 8)
    part = binary_part(value, from, 5)
    {first, 5} = :binary.match(value, part)
    {next, 5} = :binary.match(value, part, scope: {from, byte_size(value) - from})
    all = length(:binary.matches(value, part))
    [before | _] = :binary.split(value, part)
    changed = :binary.replace(value, part, "new", [:global])
    "#{first} #{next} #{all} #{byte_size(before)} #{digest(changed, 4)}"
  end

  defp search(_, _random), do: "too short"

  # Some steps of a loop that takes bytes off the front.
  defp walk(_rest, sum, 0), do: sum
  defp walk(<<byte, rest::binary>>, sum, left), do: walk(rest, rem(sum * 31 + byte, 1_000_003), left - 1)
  defp walk(_, sum, _left), do: sum

  # All bytes.
  defp digest(<<byte, rest::binary>>, sum), do: digest(rest, rem(sum * 257 + byte, 1_000_003))
  defp digest(_, sum), do: sum
end
