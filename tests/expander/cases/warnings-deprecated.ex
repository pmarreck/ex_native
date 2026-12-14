# Code Elixir warns of as it expands: the reserved aliases True, False
# and Nil, parentheses on a remote capture of arity 0 and on a bitstring
# type, and imports whose options list a function twice or one the
# module does not export, warned of in the reverse of their order.
defmodule ExpanderCase.WarningsDeprecated do
  import String, only: [upcase: 1, upcase: 1, nope: 0, downcase: 1, missing: 2]
  import Enum, except: [map: 2, map: 2]

  def reserved, do: {True, False, Nil}

  def capture, do: &System.os_time()/0

  def bits(<<head::binary()-size(1), rest::binary>>), do: {head, rest}

  def cased(text), do: {upcase(text), downcase(text), count([text])}
end
