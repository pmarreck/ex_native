defmodule NativeMathFixture do
  def main do
    case System.argv() do
      ["values" | arguments] ->
        values(arguments)

      ["error", function, left, right] ->
        IO.puts("before")
        print_bits(evaluate(function, left, right))

      ["order"] ->
        print_bits(:math.pow(observed("left", 2), observed("right", 3)))

      _ ->
        raise ArgumentError, "unknown math test"
    end
  end

  def constants do
    IO.puts(:math.pi() === 3.141592653589793)
    IO.puts(:math.tau() === 6.283185307179586)
  end

  defp values([]), do: :ok

  defp values([function, left, right | rest]) do
    try do
      print_bits(evaluate(function, left, right))
    rescue
      _ in ArithmeticError -> IO.puts("badarith")
    end

    values(rest)
  end

  defp observed(label, value) do
    IO.puts(label)
    value
  end

  defp print_bits(value) do
    <<bits::unsigned-64>> = <<value::float-64>>
    IO.puts(bits)
  end

  defp argument("bad_atom"), do: :not_a_number
  defp argument("bad_binary"), do: "not a number"
  defp argument(<<"i:", digits::binary>>), do: String.to_integer(digits)

  defp argument(<<"f:", hexadecimal::binary>>) do
    bits = String.to_integer(hexadecimal, 16)
    <<value::float-64>> = <<bits::unsigned-64>>
    value
  end

  defp evaluate("pi", _, _), do: :math.pi()
  defp evaluate("tau", _, _), do: :math.tau()
  defp evaluate("acos", left, _), do: :math.acos(argument(left))
  defp evaluate("acosh", left, _), do: :math.acosh(argument(left))
  defp evaluate("asin", left, _), do: :math.asin(argument(left))
  defp evaluate("asinh", left, _), do: :math.asinh(argument(left))
  defp evaluate("atan", left, _), do: :math.atan(argument(left))
  defp evaluate("atanh", left, _), do: :math.atanh(argument(left))
  defp evaluate("ceil", left, _), do: :math.ceil(argument(left))
  defp evaluate("cos", left, _), do: :math.cos(argument(left))
  defp evaluate("cosh", left, _), do: :math.cosh(argument(left))
  defp evaluate("erf", left, _), do: :math.erf(argument(left))
  defp evaluate("erfc", left, _), do: :math.erfc(argument(left))
  defp evaluate("exp", left, _), do: :math.exp(argument(left))
  defp evaluate("floor", left, _), do: :math.floor(argument(left))
  defp evaluate("log", left, _), do: :math.log(argument(left))
  defp evaluate("log10", left, _), do: :math.log10(argument(left))
  defp evaluate("log2", left, _), do: :math.log2(argument(left))
  defp evaluate("sin", left, _), do: :math.sin(argument(left))
  defp evaluate("sinh", left, _), do: :math.sinh(argument(left))
  defp evaluate("sqrt", left, _), do: :math.sqrt(argument(left))
  defp evaluate("tan", left, _), do: :math.tan(argument(left))
  defp evaluate("tanh", left, _), do: :math.tanh(argument(left))
  defp evaluate("atan2", left, right), do: :math.atan2(argument(left), argument(right))
  defp evaluate("fmod", left, right), do: :math.fmod(argument(left), argument(right))
  defp evaluate("pow", left, right), do: :math.pow(argument(left), argument(right))
end
