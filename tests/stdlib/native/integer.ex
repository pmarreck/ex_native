# The Integer functions that Elixir's Integer tests (upstream) do not call,
# built natively from ExNative's own Integer and compared with BEAM's output
# (flake check stdlibNative). to_char_list/1,2 are deprecated.
defmodule NativeStdlibInteger do
  def main do
    IO.inspect(Integer.to_char_list(42))
    IO.inspect(Integer.to_char_list(-255, 16))
  end
end
