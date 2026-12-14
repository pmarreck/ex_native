defmodule NativeNilArithmetic do
  def main do
    case System.argv() do
      ["get_and_update"] ->
        IO.inspect(Keyword.get_and_update([a: 1, b: 2, a: 3], :a, fn value -> {value, value + 10} end))

      ["missing"] ->
        IO.inspect(Keyword.get_and_update([a: 1], :b, fn value -> {value, value + 10} end))

      ["rescue", value] ->
        try do
          IO.inspect(binary("+", parse(value), 10))
        rescue
          error in ArithmeticError -> IO.puts(Exception.message(error))
        end

      ["catch", value] ->
        try do
          IO.inspect(binary("+", parse(value), 10))
        catch
          kind, reason -> IO.inspect({kind, reason})
        end

      ["guard", value] ->
        IO.inspect(guarded(parse(value)))

      ["order", left, right] ->
        IO.inspect(ordered(parse(left), parse(right)))

      [operation, left, right] ->
        IO.inspect(binary(operation, parse(left), parse(right)))

      [operation, value] ->
        IO.inspect(unary(operation, parse(value)))
    end
  end

  defp parse("nil"), do: nil
  defp parse(text), do: String.to_integer(text)

  defp binary("+", left, right), do: left + right
  defp binary("-", left, right), do: left - right
  defp binary("*", left, right), do: left * right
  defp binary("/", left, right), do: left / right
  defp binary("div", left, right), do: div(left, right)
  defp binary("rem", left, right), do: rem(left, right)
  defp binary("float", left, _right), do: left * 2.5

  defp unary("-", value), do: -value
  defp unary("+", value), do: +value

  defp guarded(value) when value + 1 > 2, do: :big
  defp guarded(_value), do: :other

  defp ordered(left, right), do: (IO.puts("left"); left) + (IO.puts("right"); right)
end
