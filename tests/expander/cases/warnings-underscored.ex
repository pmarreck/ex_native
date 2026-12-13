# Underscored variables: one a pattern holds twice, one read after a
# pattern defines it, and one whose size a bitstring segment reads
# unpinned from before the match.
defmodule ExpanderCase.WarningsUnderscored do
  def same({_pair, _pair}), do: :same

  def read_back(_value), do: _value

  def sized(size, binary) do
    <<head::size(size), _::binary>> = binary
    head
  end
end
