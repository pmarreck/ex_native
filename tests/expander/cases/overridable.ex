defmodule OverrideExample do
  def handle(:first), do: :first
  def handle(other), do: {:other, other}
  defp hidden(x), do: x + 2
  def stay(n), do: hidden(n)
  defoverridable handle: 1, hidden: 1, stay: 1
  def handle(x), do: {x, :override}
  defp hidden(x), do: x * 2
end

defmodule OverrideAgain do
  defmacro value, do: :first
  defoverridable value: 0
  defmacro value, do: :second
  defoverridable value: 0
end

defmodule OverrideClient do
  require OverrideAgain
  def marker, do: OverrideAgain.value()
end

defmodule OverrideDefaults do
  def bounds(low, high \\ 1), do: {low, high}
  defoverridable bounds: 2
  def bounds(low, high, extra \\ 2), do: {low, high, extra}

  def label(x), do: {:old, x}
  defoverridable label: 1
  defp label(:ok), do: :success
  defp label(x), do: {:new, x}
  def run(x), do: {bounds(x), bounds(x, 10), label(x)}
end

defmodule OverrideRunner do
  def main do
    IO.inspect({OverrideExample.handle(:first), OverrideExample.stay(3), OverrideClient.marker()})
    IO.inspect(OverrideDefaults.run(:ok))
    IO.inspect(OverrideDefaults.run(3))
  end
end
