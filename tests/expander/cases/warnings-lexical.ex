# Directives left unused, warned of at the end of the file: a function an
# import's :only names that no call reaches, a require whose alias is
# unused too, aliases unused or silenced with warn: false, imports outside
# a function, inside one and at the top level of the file, and an import
# that replaces the entry of an earlier one of the same module.
defmodule ExpanderLexicalHelpers do
  def one, do: 1
  def two, do: 2
  def three, do: 3
end

import String, only: [upcase: 1]

defmodule ExpanderLexical do
  import ExpanderLexicalHelpers, only: [one: 0, two: 0]
  require ExpanderLexicalHelpers, as: Helpers
  alias ExpanderLexicalHelpers, as: Unread
  alias ExpanderLexicalHelpers, as: Quiet, warn: false

  def uses_one, do: one()

  def silenced do
    import ExpanderLexicalHelpers, only: [two: 0], warn: false
    :ok
  end

  def in_function do
    import Bitwise
    :ok
  end
end

defmodule ExpanderLexicalReplaced do
  import Bitwise, only: [band: 2]

  def replaced do
    import Bitwise, only: [bor: 2]
    bor(1, 2)
  end
end
