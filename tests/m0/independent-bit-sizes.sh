# The outer width is a read in Erlang, which has no pin operator. Keep a
# genuine Elixir warning in the same project to detect blanket suppression.
mkdir -p bit_sizes/{lib,src}
cat >bit_sizes/mix.exs <<'EX'
defmodule Sizes.MixProject do
  use Mix.Project
  def project, do: [app: :bit_sizes, version: "0.1.0"]
end
EX
cat >bit_sizes/src/bit_sizes.erl <<'ERL'
-module(bit_sizes).
-export([run/0]).
run() -> chunks(1, <<"abcd">>).
chunks(N, B) ->
    { [X || <<X:(N * 8), _:8>> <= B],
      [X || <<_:8, X:(N * 8)>> <= B, X > 98],
      [X || Bytes <- [B, <<"ef">>], <<X:8, _:8>> <= Bytes],
      << <<X/binary>> || <<X:N/binary, _:N/binary>> <= B >> }.
ERL
cat >bit_sizes/lib/sizes.ex <<'EX'
defmodule Sizes do
  def main do
    IO.inspect(:bit_sizes.run())
    IO.inspect(first(8, "abc"))
  end
  defp first(width, bin) do
    <<n::size(width), _::binary>> = bin
    n
  end
end
EX
if [[ $mode == oracle ]]; then
  (cd bit_sizes && mix compile)
fi
for target in native actor; do
  observe bit_sizes "$target" Sizes.main "bit-sizes-$target"
  if [[ $mode == rust ]]; then
    exn check bit_sizes "--$target" --entry Sizes.main/0 2>pin.log
    test "$(grep -Fc 'inside size(...)' pin.log)" = 1
    grep -F 'inside size(...)' pin.log | grep -F width
  fi
done
