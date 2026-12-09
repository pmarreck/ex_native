defmodule NativeFloatMultiplyBlame do
  def main do
    [mode, left, right] = System.argv()
    left = elem(Float.parse(left), 0)
    right = elem(Float.parse(right), 0)

    case mode do
      "print" ->
        IO.puts(Float.to_string(multiply(left, right)))

      "mixed" ->
        IO.puts(Float.to_string(multiply(left, 2)))

      "rescue" ->
        try do
          IO.puts(Float.to_string(multiply(left, right)))
        rescue
          error in ArithmeticError -> IO.puts(Exception.message(error))
        end

      "catch" ->
        try do
          IO.puts(Float.to_string(multiply(left, right)))
        catch
          :error, :badarith -> IO.puts("raw badarith")
        end

      "anonymous" ->
        {:done, product} =
          Enumerable.reduce([right], {:cont, 0.0}, fn right, _ -> {:cont, multiply(left, right)} end)

        IO.puts(Float.to_string(product))
    end
  end

  defp multiply(left, right), do: left * right
end
