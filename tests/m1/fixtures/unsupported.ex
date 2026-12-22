defmodule Unsupported do
  def finite_list, do: [1 | :tail]

  def main do
    # Bare rescue without a class list has no native lowering here.
    try do hd(System.argv()) rescue e -> e end
  end
end
