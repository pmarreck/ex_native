# SideBySide from elixir-snippets at 5f9a5e3. See LICENSE for redistribution terms.
defmodule SideBySide do

  def test(ary) when is_list(ary) do
    (Enum.dedup(ary) |> length) <= 3
  end

end


defmodule NativeSideBySide do
  def main do
    IO.puts(SideBySide.test([0,0,0,0,1,1,1,0,0]))
    IO.puts(SideBySide.test([0,0,1,1,0,0,1,1,0,0]))
    IO.puts(SideBySide.test([0,0,0,0,0,0,0]))
    IO.puts(SideBySide.test([1,1,1,0,0,0,1,1,1]))
    IO.puts(SideBySide.test(System.argv()))

    mixed = [nil, nil, 1, 1.0, 1.0, 1, {:seen, 3}, {:seen, 3}, :ok]
    expected = [nil, 1, 1.0, 1, {:seen, 3}, :ok]
    IO.puts(Enum.dedup(mixed) === expected)
  end
end
