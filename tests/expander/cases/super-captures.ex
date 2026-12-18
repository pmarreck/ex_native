defmodule MacroCapture do
  defmacro m(x), do: x
  defoverridable m: 1
  defmacro m(x), do: (&super/1).(x)
  def run, do: m(5)
end
defmodule Sequence do
  def f(x, y), do: {x, y}
  defoverridable f: 2
  def f(x, y), do: (&super(&2, &1)).(x, y)
end

defmodule Restored do
  def label(x), do: {:original, x}
  defoverridable label: 1
  def label(x), do: {:second, super(x)}
  defoverridable label: 1

  defp text(x), do: x
  defoverridable text: 1
  defp text(x), do: (fn y -> super(y) end).(x)
  def run, do: {label(1), text(2)}
end
