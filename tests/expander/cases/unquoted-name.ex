# Functions named by unquote of an atom, as a name the parser would not
# take is written: in/2, which Erlang's queue module defines, and one
# with a guard, called from another function.
defmodule ExpanderCase.UnquotedName do
  def unquote(:in)(value, queue), do: {value, queue}
  def unquote(:of)(x) when is_integer(x), do: x + 1
  def unquote(:unquote)(value) when is_integer(value), do: value
  def unquote(:unquote_splicing)(values), do: values
  def both(x), do: {__MODULE__.in(x, []), of(x)}
end
