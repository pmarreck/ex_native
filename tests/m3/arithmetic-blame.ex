defmodule NativeArithmeticBlame do
  def small do
    case System.argv() do
      ["div", "zero"] -> IO.puts(divide(-17, 0))
      ["rem", "zero"] -> IO.puts(remainder(-17, 0))
      ["div", "nonzero"] -> IO.puts(divide(-17, 3))
      ["rem", "nonzero"] -> IO.puts(remainder(-17, 3))
    end
  end

  def wide do
    [operator, left, right] = System.argv()
    left = String.to_integer(left)
    right = String.to_integer(right)
    result =
      case operator do
        "div" -> divide(left, right)
        "rem" -> remainder(left, right)
      end

    IO.puts(result)
  end

  defp divide(left, right) do
    div((IO.puts("left"); left), (IO.puts("right"); right))
  end

  defp remainder(left, right) do
    rem((IO.puts("left"); left), (IO.puts("right"); right))
  end
end
