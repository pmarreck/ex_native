defmodule NativeSortedKeyRecord do
  defstruct [:label]
end

defmodule NativeSortedMapKeys do
  def main do
    [mode, text] = System.argv()
    display = [custom_options: [sort_maps: true]]

    tuples = %{
      {:item, "a"} => text,
      {:item, -1} => "integer field",
      {:item, {1}} => "nested tuple field",
      {:short} => "short tuple",
      {} => "empty tuple"
    }

    mixed = %{
      {:tuple, 1} => text,
      :flag => "atom",
      -123_456_789_012_345_678_901 => "wide integer",
      2 => "small integer",
      <<255>> => "non-UTF-8 key",
      "é" => "text key"
    }

    IO.puts(inspect(tuples, display))
    IO.puts(inspect(mixed, display))
    IO.puts(inspect(mixed, limit: 3, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{key(mode) => 1, Elixir => 2, plain: 3}, display))
    IO.puts(inspect(%{:__struct__ => 5, {:tuple} => 2}, display))
  end

  def unsorted do
    IO.puts(inspect(%{{:tuple} => 2, 1 => 3, :flag => 4}))
  end

  def unsorted_single do
    IO.puts(inspect(%{{:tuple} => 2}))
  end

  def struct_tag do
    [mode] = System.argv()
    key = if mode == "record", do: :label, else: {:tuple}
    IO.puts(inspect(%{:__struct__ => NativeSortedKeyRecord, key => "record"}, custom_options: [sort_maps: true]))
  end

  def float_key do
    IO.puts(inspect(%{{:n, 1} => "z", {:n, 1.0} => "a"}, custom_options: [sort_maps: true]))
  end

  defp key("quoted"), do: :"hello world"
  defp key("alias"), do: String
  defp key("prefix"), do: :"Elixir.foo"
  defp key(_), do: {:tuple, 1}
end
