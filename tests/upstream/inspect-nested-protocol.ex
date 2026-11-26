defmodule NativeNestedDocument do
  defstruct [:value]
end

defimpl Inspect, for: NativeNestedDocument do
  def inspect(%NativeNestedDocument{value: value}, _opts), do: document(value)
  defp document(value), do: value
end

defmodule NativeNestedStock do
  defstruct [:holder]
end

defmodule NativeInspectOptionDocument do
  defstruct []
end

defimpl Inspect, for: NativeInspectOptionDocument do
  def inspect(_item, options) do
    case {options.limit, options.width, options.pretty, options.base, options.printable_limit} do
      {199, 80, false, :decimal, 4096} -> "first default"
      {197, 80, false, :decimal, 4096} -> "nested default"
      {196, 80, false, :decimal, 4096} -> "last default"
      {3, 80, false, :decimal, 4096} -> "three"
      {2, 80, false, :decimal, 4096} -> "two"
      {1, 80, false, :decimal, 4096} -> "one"
      {0, 80, false, :decimal, 4096} -> "zero"
      {:infinity, :infinity, true, :hex, 2} -> custom(options)
      _ -> "unexpected nested options"
    end
  end

  defp custom(options) do
    case {options.binaries, options.charlists, options.syntax_colors, options.custom_options} do
      {:as_strings, :as_lists, [atom: :green], [sort_maps: true]} -> "custom options"
      _ -> "unexpected nested modes"
    end
  end
end

defmodule NativeNestedInspection do
  def main do
    [word] = System.argv()
    item = %NativeNestedDocument{value: evaluated(word)}
    IO.puts(inspect({item, [item]}))
    IO.puts(inspect(%{nested: item}, syntax_colors: [map: :green, atom: :red]))
    IO.puts(inspect(%NativeNestedStock{holder: item}))
    IO.puts(inspect({item, item}, pretty: true, width: 5))
    IO.puts(inspect({item, item}, limit: 1))
    IO.puts(inspect({item, item}, limit: 0))

    bytes = %NativeNestedDocument{value: <<255>>}
    IO.puts(inspect({bytes}) == <<123, 255, 125>>)
  end

  def option_sensitive do
    item = %NativeInspectOptionDocument{}
    value = {item, [item], item}
    IO.puts(inspect(value))
    IO.puts(inspect(value, limit: 4))
    IO.puts(inspect(value, limit: 3))
    IO.puts(inspect(value, limit: 0))
    IO.puts(inspect(%{<<0, 1>> => item}, limit: 3))
    IO.puts(inspect(%NativeNestedStock{holder: item}, limit: 1))
    IO.puts(inspect([item | item], limit: 1))

    options = [
      width: 31,
      limit: :infinity,
      width: :infinity,
      pretty: true,
      base: :hex,
      printable_limit: 2,
      binaries: :as_strings,
      charlists: :as_lists,
      syntax_colors: [atom: :green],
      custom_options: [sort_maps: true]
    ]

    IO.puts(IO.inspect(evaluated(value), options) === value)
  end

  defp evaluated(word) do
    IO.puts("evaluated")
    word
  end
end
