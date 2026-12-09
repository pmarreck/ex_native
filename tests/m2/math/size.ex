defmodule NativeMathSize do
  # Three programs that differ only in the :math functions they call, for
  # the math check's size budgets: libm alone, one correctly rounded
  # function, and all twenty. Each prints the bits of its results.

  def floor_only do
    x = argument()
    print([:math.floor(x)])
  end

  def exp_only do
    x = argument()
    print([:math.floor(x), :math.exp(x)])
  end

  def all_twenty do
    x = argument()
    y = x / 4.0

    print([
      :math.floor(x),
      :math.acos(y),
      :math.acosh(x + 1.0),
      :math.asin(y),
      :math.asinh(x),
      :math.atan(x),
      :math.atan2(x, 2.0),
      :math.atanh(y),
      :math.cos(x),
      :math.cosh(x),
      :math.erf(x),
      :math.erfc(x),
      :math.exp(x),
      :math.log(x + 1.0),
      :math.log10(x + 1.0),
      :math.log2(x + 1.0),
      :math.pow(x, 1.5),
      :math.sin(x),
      :math.sinh(x),
      :math.tan(x),
      :math.tanh(x)
    ])
  end

  defp argument do
    [text] = System.argv()
    {value, ""} = Float.parse(text)
    value
  end

  defp print(values) do
    for value <- values do
      <<bits::unsigned-64>> = <<value::float-64>>
      IO.puts(bits)
    end
  end
end
