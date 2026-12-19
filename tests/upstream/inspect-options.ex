defmodule NativeInspectMapLiterals do
  defmacro numbered(size) do
    {:%{}, [], Enum.map(size..1//-1, &{&1, &1})}
  end
end

defmodule NativeInspectOptions do
  require NativeInspectMapLiterals

  def hashed_map do
    IO.puts(inspect(NativeInspectMapLiterals.numbered(33)))
  end

  def main do
    [text] = System.argv()
    IO.puts(inspect(<<0, 255>>, printable_limit: 0))
    IO.puts(inspect([:entry], printable_limit: 0))
    IO.puts(inspect([65, 66 | :end], printable_limit: 2))
    IO.puts(inspect([65, 66 | :end], printable_limit: 3))
    IO.puts(inspect(<<1, 5::3>>, limit: 1))
    IO.puts(inspect(<<1, 5::3>>, limit: :infinity))
    IO.puts(inspect([{1, 2}, {3, 4}, :end], limit: 4))
    IO.puts(inspect([<<0, 255>>, :end], limit: 2))
    IO.puts(inspect(%{2 => :second, 1 => :first}, limit: 1, custom_options: [sort_maps: true]))
    IO.puts(inspect([1, 2], limit: 1, limit: :infinity))
    IO.puts(inspect(NativeInspectMapLiterals.numbered(32), limit: 3, custom_options: [sort_maps: true]))
    IO.puts(inspect(%{<<255>> => 2, <<"a">> => 1, <<0>> => 0}, custom_options: [sort_maps: true]))

    value = IO.inspect(read_value(text), pretty: true, width: :infinity, printable_limit: 2)
    IO.puts(value == {text, :second})
  end

  defp read_value(text) do
    IO.puts("read value")
    {text, :second}
  end
end
