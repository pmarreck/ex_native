defmodule ExpanderCase.WarningsMap do
  def repeated(x), do: %{key: 0, key: x, key: 2}
  def update(map), do: %{map | "x" => 1, "x" => 2}
  def pair, do: %{{:ok, 1} => :a, {:ok, 1} => :b}
  def distinct, do: %{1 => :integer, 1.0 => :float}
  def dynamic(k), do: %{k => 1, k => 2}
end
