defmodule NativeMapDeterminism do
  # Small maps never hash, so iterating them gives the same result on every
  # run, including maps that no code ever updates. Large maps hash with a
  # per-process secret and may iterate differently between runs; `large` is
  # the control that shows the check can see a difference.
  def small do
    ints = %{1 => 10, 2 => 20, 3 => 30, 4 => 40}
    atoms = %{north: 1, east: 2, south: 3, west: 4, up: 5}
    texts = %{"alpha" => 1, "bravo" => 2, "charlie" => 3, "delta" => 4, "echo" => 5, "foxtrot" => 6}

    full = %{
      1 => :a, 2 => :b, 3 => :c, 4 => :d, 5 => :e, 6 => :f, 7 => :g, 8 => :h,
      9 => :i, 10 => :j, 11 => :k, 12 => :l, 13 => :m, 14 => :n, 15 => :o, 16 => :p
    }

    IO.puts(inspect(for({key, value} <- ints, do: key + value)))
    IO.puts(inspect(Enum.map(ints, fn {key, value} -> key * value end)))
    IO.puts(inspect(Enum.reduce(ints, [], fn {key, _}, acc -> [key | acc] end)))
    IO.puts(inspect(for({_, value} <- atoms, do: value)))
    IO.puts(inspect(Enum.reduce(atoms, 0, fn {_, value}, acc -> acc * 10 + value end)))
    IO.puts(inspect(for({key, _} <- texts, do: String.upcase(key))))
    IO.puts(inspect(Enum.map(full, fn {key, _} -> key end)))
    IO.puts(inspect(Enum.reduce(full, [], fn {_, value}, acc -> [value | acc] end)))
  end

  # Maps iterate in insertion order at every size. The keys are scrambled so that
  # neither numeric nor hash order matches the order they were written in.
  def large do
    order = [17, 3, 40, 22, 9, 31, 1, 28, 14, 36, 5, 25, 38, 12, 20, 33, 7, 29, 2, 16, 39, 10, 24, 35, 6, 19, 30, 13, 37, 4, 26, 21, 8, 32, 15, 27, 34, 11, 23, 18]

    big = %{
      17 => 1, 3 => 1, 40 => 1, 22 => 1, 9 => 1, 31 => 1, 1 => 1, 28 => 1, 14 => 1, 36 => 1,
      5 => 1, 25 => 1, 38 => 1, 12 => 1, 20 => 1, 33 => 1, 7 => 1, 29 => 1, 2 => 1, 16 => 1,
      39 => 1, 10 => 1, 24 => 1, 35 => 1, 6 => 1, 19 => 1, 30 => 1, 13 => 1, 37 => 1, 4 => 1,
      26 => 1, 21 => 1, 8 => 1, 32 => 1, 15 => 1, 27 => 1, 34 => 1, 11 => 1, 23 => 1, 18 => 1
    }

    IO.puts(Enum.map(big, fn {key, _} -> key end) == order)
    IO.puts(inspect(Enum.map(big, fn {key, _} -> key end)))
  end

  # A control for the comparison the check makes: it prints its arguments, so
  # two runs with different arguments must differ and with equal ones must not.
  def control do
    IO.puts(Enum.join(System.argv(), ","))
  end
end
