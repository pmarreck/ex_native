# The Keyword functions that Elixir's Keyword tests (upstream) do not call,
# built natively from ExNative's own Keyword and compared with BEAM's output
# (flake check stdlibNative). delete/3, map/2 and size/1 are deprecated.
defmodule NativeStdlibKeyword do
  def main do
    IO.inspect(Keyword.new([{:a, 1}, {:b, 2}], fn {key, value} -> {key, value * 2} end))
    IO.inspect(Keyword.delete([a: 1, b: 2, a: 1, a: 3], :a, 1))
    IO.inspect(Keyword.map([a: 1, b: 2], fn {_key, value} -> value * 2 end))
    IO.inspect(Keyword.size([a: 1, b: 2]))
  end
end
