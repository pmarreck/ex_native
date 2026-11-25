defmodule NativeScalarInspect do
  def main do
    value =
      case List.first(System.argv(), "unicode") do
        "unicode" -> :こんにちは世界
        "decomposed" -> :"olá"
        "number" -> 123_456_789_012_345_678_901_234_567_890
        "float" -> -1.0e-10
        "decimal-limit" -> 9.999999999999998e15
        "exponent-limit" -> 1.0e16
        "negative-zero" -> -0.0
        "bits" -> <<String.duplicate(<<255>>, 200)::binary, 3::size(2)>>
        "binary" -> <<0, 255, 97>>
        _ -> nil
      end

    IO.puts(inspect(observe(value)))
  end

  defp observe(value) do
    IO.puts("evaluated")
    value
  end
end

defmodule NativeStructuredInspect do
  def main do
    [size] = System.argv()
    size = String.to_integer(size)
    binary = :binary.copy(<<0>>, size)
    chars = List.duplicate(?a, size)

    IO.puts(inspect(mark({:ok, [], [1, "b", 3], [7, 27, 127], {<<7::3>>, 1.0e10}})))
    IO.puts(inspect([{:"hy-phen", 1}, {:"::", 2}, {:olá, 3}, {Elixir, 4}]))
    IO.puts(inspect([{:a, 1}, {String, 2}]))
    IO.puts(inspect([{:a, 1}, :next, {:a, 2}]))
    IO.puts(inspect({[binary, :next], "done"}))
    IO.puts(inspect({List.duplicate(1, size), [2, 3], :done}))
    IO.puts(inspect({chars ++ [nil], :done}))

    tree = nest(size)
    IO.puts(inspect(tree))
  end

  defp mark(value) do
    IO.puts("evaluated input")
    value
  end

  defp nest(0), do: [:last]
  defp nest(size) when size > 0, do: [0, nest(size - 1)]
end

defmodule NativeInspectRecord do
  defstruct [:second, :first, :"::"]
end

defmodule NativeInspectCustom do
  defstruct [:value]
end

defimpl Inspect, for: NativeInspectCustom do
  def inspect(%NativeInspectCustom{value: value}, options), do: document(value, options)

  defp document(value, options) do
    case {options.limit, options.pretty, options.width} do
      {200, false, 80} -> value
      _ -> "unexpected inspect options"
    end
  end
end

defmodule NativeInspectRaises do
  defstruct []
end

defimpl Inspect, for: NativeInspectRaises do
  def inspect(_term, _options), do: raise("cannot inspect")
end

defmodule NativeStructInspect do
  def main do
    record = %NativeInspectRecord{second: "second", first: [1, 2], "::": :ready}
    IO.puts(inspect({record, [record]}))

    try do
      raise "inspection example"
    rescue
      error in RuntimeError -> IO.puts(inspect(error))
    end
  end

  def custom do
    IO.puts(inspect(%NativeInspectCustom{value: custom_value()}))
  end

  def custom_raising do
    IO.puts(inspect(%NativeInspectRaises{}))
  end

  defp custom_value do
    IO.puts("value evaluated")
    "chosen by implementation"
  end
end

defmodule NativeMapInspect do
  def main do
    [text] = System.argv()

    IO.puts(inspect(%{}, []))
    IO.puts(inspect(%{text => :single}))
    IO.puts(inspect(packet(text)))
    IO.puts(inspect(%{z: 0, m: %{z: :last, a: :first}, a: text}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{:one => text, String => :module}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{Elixir => :root, z: 1}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{éclat: :こんにちは世界}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{a: List.duplicate(0, 205), z: :last}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{5 => text, -123_456_789_012_345_678_901 => 1, -9 => 2}, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{<<255>> => text, <<0>> => :zero, "abc" => 3}, custom_options: [sort_maps: true]))
  end

  def unsorted do
    IO.puts(inspect(%{z: 2, a: 1}))
  end

  defp packet(text), do: {:reply, %{nested: %{text: text}}}
end

defmodule NativeMapInspectStructTag do
  def main do
    IO.puts(inspect(%{__struct__: NativeInspectRecord}, custom_options: [sort_maps: true]))
  end
end
