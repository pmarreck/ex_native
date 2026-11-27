defmodule ErlangTranslationCases.Funs do
  @moduledoc false
  # Function arguments of the Erlang translation oracle's calls. They are
  # named so that a call's arguments can be written as source, which the
  # native oracle project in native_oracle.exs needs.

  def cons(x, acc), do: [x | acc]
  def double_integer(x), do: is_integer(x) and {true, x * 2}
  def pair_values(_key, a, b), do: {a, b}
  def even_key(key, _value), do: rem(key, 2) == 0
  def swap_cons(key, value, acc), do: [{value, key} | acc]
end
