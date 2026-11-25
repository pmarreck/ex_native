defmodule NativeInspectionWidths do
  defmacro print_widths(value) do
    renderings =
      for width <- [0, 1, 4, 8, 10, 16, 20, 40, 80] do
        quote do
          IO.puts(inspect(snapshot, pretty: true, width: unquote(width), custom_options: [sort_maps: true]))
        end
      end

    quote do
      snapshot = unquote(value)
      unquote_splicing(renderings)
    end
  end
end

defmodule NativeInspectWidth do
  import NativeInspectionWidths

  def main do
    [text] = System.argv()

    print_widths({1, text, 3})
    print_widths([1, text, 3])
    print_widths([[1, 2, 3], [4, 5, [6, 7]], []])
    print_widths({[text, "γ", "δ"], [foo: [1, 2, 3], baz: [4, 5, 6]], 8})
    print_widths(%{1 => text, 2 => ["second", "last"]})
    print_widths([1, 2, 3, 4, 5 | 42])
    print_widths(<<1, 2, 3, 4, 5>>)
    print_widths(<<1, 2, 3, 4, 5, 9::4>>)

    value = Enum.map(1..4, fn _ -> {"long label", text} end)
    IO.puts(IO.inspect(value) === value)
    IO.puts(IO.inspect(value, width: 18, limit: 5) === value)
    IO.puts(IO.inspect(value, width: :infinity) === value)
  end
end
