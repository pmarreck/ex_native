defmodule NativeMapDeterminism do
  # Small maps never hash, so iterating them gives the same result on every
  # run, including maps that no code ever updates.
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

  # A control for the comparison the check makes: it prints its arguments, so
  # two runs with different arguments must differ and with equal ones must not.
  def control do
    IO.puts(Enum.join(System.argv(), ","))
  end
end
