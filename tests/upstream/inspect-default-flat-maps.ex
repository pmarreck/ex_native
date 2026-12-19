defmodule NativeDefaultFlatMapRecord do
  defstruct [:name]
end

defmodule NativeDefaultFlatMaps do
  @at_limit Map.put(Map.new(0..30, &{&1, &1}), :marker, 31)
  @too_large Map.put(@at_limit, 32, 32)

  def main do
    [mode, word] = System.argv()
    render(mode, word)
  end

  def render(mode, word) do
    IO.puts(inspect(%{
      key(mode) => word,
      2 => "two",
      {:exnative_flatmap_probe_zeta} => "zeta tuple",
      {:exnative_flatmap_probe_alpha} => "alpha tuple",
      <<255>> => "raw key"
    }, custom_options: [sort_maps: true]))

    IO.inspect(%{
      {:exnative_flatmap_probe_zeta} => word,
      {:exnative_flatmap_probe_alpha} => 1
    })

    IO.puts(inspect(%{{:singleton} => word}))
    IO.puts(inspect(%{:__struct__ => 5, {:tuple} => word}))
    IO.puts(inspect(@at_limit))
  end

  def atom_order do
    IO.puts(inspect(%{
      exnative_flatmap_probe_zeta: "zeta value",
      exnative_flatmap_probe_alpha: "alpha value"
    }))
  end

  def two_possible_atoms do
    [first, second] = System.argv()
    IO.puts(inspect(%{key(first) => 1, key(second) => 2, 0 => 3}))
  end

  def too_large do
    IO.puts(inspect(@too_large))
  end

  def possible_struct do
    IO.puts(inspect(%{:__struct__ => NativeDefaultFlatMapRecord, {:name} => "café"}))
  end

  defp key("atom"), do: :exnative_flatmap_probe_zeta
  defp key("other"), do: :exnative_flatmap_probe_alpha
  defp key(_), do: {:typed, 1}
end
