defmodule Unsupported do
  def finite_list, do: [1 | :tail]

  def main do
    [size] = System.argv()
    [0 | nested(String.to_integer(size))]
  end

  defp nested(0), do: [:last]
  defp nested(size) when size > 0, do: [size, nested(size - 1)]
end
