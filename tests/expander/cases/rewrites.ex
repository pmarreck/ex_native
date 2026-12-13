# Remote calls Elixir writes as Erlang calls, with their arguments changed
# where the rewrite changes them, and calls on aliases, atoms and the
# module itself.
defmodule ExpanderCase.Rewrites do
  def floats(x), do: {Float.to_string(x), Float.to_charlist(x)}
  def monitors(pid), do: {Process.monitor(pid), Port.monitor(pid)}
  def kernel(a, b), do: {Kernel.+(a, b), Kernel.elem({a, b}, 0), String.Chars.to_string("text")}
  def conversions(n), do: {Integer.to_string(n), Atom.to_string(:a), Tuple.to_list({n})}
  def erlang(list), do: {:lists.reverse(list), :erlang.abs(-1), Elixir.Enum.count(list)}
  def own, do: {__MODULE__.helper(), __MODULE__, __DIR__}
  def helper, do: :helped
  def negatives(x), do: {-x, +x, -(-1), - 2.5}
end
