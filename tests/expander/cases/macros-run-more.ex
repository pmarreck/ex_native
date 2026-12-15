# Macros run where they are called, further: a macro that calls a
# function of its module as it runs, one whose clauses tell the code of
# their arguments apart, one used in a guard, one that splices its
# arguments, one whose result names an alias and one that drops the
# variable it was given, which is then unused; a private macro whose
# generated result calls another, whose arguments stop that generated;
# and a call to a function of the required module, which is no macro.
defmodule ExpanderCase.MacrosRunMore.Lib do
  def bump(n), do: n + 1

  defmacro bumped(n) when is_integer(n), do: bump(n)

  defmacro kind(x) when is_atom(x), do: :atom
  defmacro kind({name, _, _}) when is_atom(name), do: name
  defmacro kind(_), do: :other

  defmacro small(x), do: quote(do: unquote(x) < 10)

  defmacro sum(items), do: quote(do: :lists.sum([0, unquote_splicing(items)]))

  defmacro chars, do: quote(do: String.Chars)
end

defmodule ExpanderCase.MacrosRunMore do
  require ExpanderCase.MacrosRunMore.Lib
  alias ExpanderCase.MacrosRunMore.Lib

  defmacrop inner(x), do: quote(do: {unquote(x) + 1, :inner})
  defmacrop outer(x), do: quote(generated: true, do: inner(unquote(x)))

  def a, do: Lib.bumped(41)
  def b(y), do: {Lib.kind(:x), Lib.kind(y), Lib.kind(1)}
  def c(x) when Lib.small(x), do: :small
  def c(_), do: :big
  def d, do: Lib.sum([1, 2, 3])
  def e, do: Lib.chars()
  def f(z), do: outer(z)
  def g, do: Lib.bump(1)
end
