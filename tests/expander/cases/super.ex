defmodule Previous do
  def inc(x), do: x + 1
  defoverridable inc: 1
  def inc(x), do: super(x) + 2
  defoverridable inc: 1
  def inc(x), do: {super(x), super(x + 1)}

  defp label(:ok), do: :good
  defp label(x), do: {:other, x}
  defoverridable label: 1
  def label(:override), do: :overridden
  def label(x), do: super(x)

  defmacro twice(n), do: quote(do: unquote(n) * 2)
  defoverridable twice: 1
  defmacro twice(n), do: quote(do: unquote(super(n)) + 1)
  def plus_one(x), do: twice(x)

  def adjust(x), do: x + 10
  defoverridable adjust: 1
  def adjust(xs), do: Enum.map(xs, &super/1)

  def main do
    IO.inspect(inc(7))
    IO.inspect({label(:ok), label(3), label(:override)})
    IO.inspect(plus_one(10))
    IO.inspect(adjust([1, 2]))
  end
end
