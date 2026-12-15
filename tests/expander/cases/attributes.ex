# Module attributes: values the module's body computes, read back into
# functions as the code that builds them, with a set again read from there
# on; @moduledoc and @compile, whose options the module keeps.
defmodule ExpanderCase.Attributes do
  @moduledoc "Attributes set and read."
  @compile {:inline, small: 0}
  @plain 5
  @nested %{list: [1, {2, 3}], tuple: {1, 2, 3}, map: %{x: 1.5}}
  @bits <<1::4>>
  @longer <<0xAB, 0xC::4>>
  @improper [1, 2 | 3]
  @empty []
  @keys %{{1, 2} => :pair, 1.0 => :float, 1 => :integer}
  @plain @plain + 1
  @reversed :lists.reverse([1, 2, 3])
  @text "text"

  def small, do: @plain
  def nested, do: @nested
  def bits, do: {@bits, @longer}
  def improper, do: {@improper, @empty}
  def keys, do: @keys
  def reversed, do: @reversed
  def guarded(x) when x == @plain, do: {x, @text}
  def captured, do: &(&1 + @plain)
  @plain :redefined
  def later, do: @plain
  def doc, do: @moduledoc
  def compile, do: @compile
end

defmodule ExpanderCase.AttributesCompile do
  @compile [:debug_info, {:inline, [f: 0, g: 1]}]
  @compile :report
  def f, do: 1
  def g(x), do: x
  def h, do: @compile
end
