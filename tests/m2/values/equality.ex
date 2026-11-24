defmodule StructuralEquality do
  def main do
    IO.puts({:ok, [1, 2.0]} == {:ok, [1.0, 2]})
    IO.puts({:ok, [1, 2.0]} === {:ok, [1.0, 2]})
    IO.puts({:ok, 0.0} !== {:ok, -0.0})
    IO.puts({:ok} != {:ok, :extra})
    IO.puts({} === {})
    IO.puts([] === [])
    IO.puts([:first, :extra] == [:first])
    IO.puts(System.argv() === ["hit"])
    IO.puts(%{1 => :x} == %{1.0 => :x})
    IO.puts(%{1 => [0.0]} == %{1 => [-0.0]})
    IO.puts(%{1 => [0.0]} === %{1 => [-0.0]})
    IO.puts(%{1 => [1], :tag => {:ok}} == %{:tag => {:ok}, 1 => [1.0]})
    IO.puts(%{1 => nil} == %{})
    IO.puts(%{} === %{})
    IO.puts(%{"hit" => 1, 1 => 2} == %{"hit" => 1, 1.0 => 2})
    IO.puts(%{"hit" => 1, 1 => 2} == %{1 => 2, "hit" => 1.0})
    IO.puts(left() == right())
    IO.puts(Map.get(%{"hit" => "yes", 99 => "number"}, List.first(System.argv(), :other), "no"))
    IO.puts(Map.has_key?(%{"hit" => "yes"}, List.first(System.argv(), :other)))
  end

  defp left do
    IO.puts("left")
    {:ok, [9_007_199_254_740_993]}
  end

  defp right do
    IO.puts("right")
    {:ok, [9_007_199_254_740_992.0]}
  end
end
