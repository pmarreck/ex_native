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
    if options.limit == 200, do: "default", else: "truncated"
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
    IO.puts(inspect({%NativeInspectOptionDocument{}}, limit: 1))
  end

  defp evaluated(word) do
    IO.puts("evaluated")
    word
  end
end
