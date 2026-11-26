defmodule NativeInspectSortedFloatMaps do
  @large Map.new(1..40, fn number -> {number / 4, number} end)

  def main do
    value = literal_map()
    IO.puts(inspect(value, custom_options: [sort_maps: true]))

    IO.puts(
      inspect({value, [%{0.0 => :zero, -1.25 => :negative}]},
        pretty: true,
        width: 23,
        custom_options: [sort_maps: true]
      )
    )

    IO.puts(inspect(value, limit: 2, custom_options: [sort_maps: true]))

    IO.puts(
      inspect(value,
        syntax_colors: [number: "<n>", map: "<m>", reset: "</>"],
        custom_options: [sort_maps: true]
      )
    )

    IO.puts(inspect(@large, limit: :infinity, custom_options: [sort_maps: true]))

    result =
      IO.inspect(mark("container", value),
        pretty: true,
        width: 23,
        custom_options: [sort_maps: true]
      )

    IO.puts(Map.get(result, -0.0))
    IO.puts(Map.has_key?(result, 0.0))
  end

  def signed_zero do
    IO.puts(inspect(%{-0.0 => :z, 0.0 => :a}, custom_options: [sort_maps: true]))
  end

  def mixed_numeric do
    IO.puts(inspect(%{1 => :z, 1.0 => :a}, custom_options: [sort_maps: true]))
  end

  def unordered do
    IO.puts(inspect(%{-2.5 => :negative, 3.0 => :positive}))
  end

  def unproven do
    key =
      case System.argv() do
        [] -> 0.0
        _ -> 1.5
      end

    IO.puts(inspect(%{key => :a, -0.0 => :z}, custom_options: [sort_maps: true]))
  end

  def inserted do
    map = Map.put(%{-0.0 => :z, 1.5 => :positive}, 0.0, :a)
    IO.puts(inspect(map, custom_options: [sort_maps: true]))
  end

  def collected do
    map = for key <- [0.0], into: %{-0.0 => :z, 1.5 => :positive}, do: {key, :a}
    IO.puts(inspect(map, custom_options: [sort_maps: true]))
  end

  def mixed_layouts do
    map =
      case System.argv() do
        [] -> %{-0.0 => :z, 1.5 => :positive}
        _ -> %{-0.0 => :z, 0.0 => :a}
      end

    IO.puts(inspect({:map, map}, custom_options: [sort_maps: true]))
  end

  defp literal_map do
    %{
      2.5 => mark("first", :positive),
      -0.0 => mark("second", :zero),
      -31.25 => mark("third", :negative),
      5.0e100 => :large,
      -5.0e-100 => :tiny_negative
    }
  end

  defp mark(message, value) do
    IO.puts(message)
    value
  end
end
