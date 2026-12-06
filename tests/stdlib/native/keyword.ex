# The Keyword functions and cases that Elixir's Keyword tests (upstream) do
# not cover, built natively from ExNative's own Keyword and compared with
# BEAM's output (flake check stdlibNative). delete/3, map/2 and size/1 are
# deprecated.
defmodule NativeStdlibKeyword do
  def main do
    IO.inspect(Keyword.new([{:a, 1}, {:b, 2}], fn {key, value} -> {key, value * 2} end))
    IO.inspect(Keyword.delete([a: 1, b: 2, a: 1, a: 3], :a, 1))
    IO.inspect(Keyword.map([a: 1, b: 2], fn {_key, value} -> value * 2 end))
    IO.inspect(Keyword.size([a: 1, b: 2]))
    IO.inspect(Keyword.merge([a: 1, b: 2], [b: 3, c: 4]))
    # An improper second list is rejected before anything is merged.
    IO.inspect(merge_error([a: 1], [{:b, 2} | :tail]))
    IO.inspect(merge_error([{"a", 1}], [b: 2]))
  end

  defp merge_error(keywords1, keywords2) do
    try do
      Keyword.merge(keywords1, keywords2)
    rescue
      error in ArgumentError -> {:argument_error, Exception.message(error)}
    end
  end
end
