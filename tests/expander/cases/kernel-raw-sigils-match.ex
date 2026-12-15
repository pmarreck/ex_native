# Uppercase sigils, which keep their text as written, ~w and ~W with
# words beyond ASCII, and match?/2 with a plain pattern, a guard using
# in, a pin, a wildcard, and inside a capture.
defmodule ExpanderCase.KernelRawSigilsMatch do
  def raw do
    {~S[one\ntwo], ~C[raw\n], ~W[one\ntwo café]s, ~W(a b)a, ~W(a b)c, ~W(a b), ~w(été naïve)}
  end

  def ok?(x), do: match?({:ok, _}, x)
  def known?(x), do: match?({k, _} when k in [:a, :b], x)
  def nonempty(x) when is_list(x), do: Enum.filter(x, &match?([_ | _], &1))
  def big?(x), do: match?(y when y > 1, x)
  def same?(x, z), do: match?(^z, x)
  def any?(x), do: match?(_, x)
end
