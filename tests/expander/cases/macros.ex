# Macros defined: defmacro with a quoted result, a guard, a block
# argument and several clauses, beside a function; then a local call to
# a macro, and a call to another module's macro, which run the macro.
defmodule ExpanderCase.Macros do
  alias ExpanderCase.Original, as: Bound
  defmacro quoted_names, do: quote(do: quote(do: {Bound.Child, Free.Child}))
  defmacro twice(x), do: quote(do: unquote(x) * 2)
  defmacro named(x) when is_atom(x), do: x
  defmacro block(do: body), do: body

  defmacro pick(:first, a, _b), do: a
  defmacro pick(_, _a, b), do: b

  def plain, do: :ok
end

# A local call to a macro defined before it, which Elixir expands by
# running the macro.
defmodule ExpanderCase.MacroCalls do
  defmacro one, do: 1
  def calls, do: one()
end

# A call to a macro of a module the file defined before.
defmodule ExpanderCase.MacroUser do
  require ExpanderCase.Macros
  alias ExpanderCase.Caller, as: Free
  def direct, do: Free.Child
  def quoted, do: ExpanderCase.Macros.quoted_names()
  def doubled, do: ExpanderCase.Macros.twice(21)
end
