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

  # The compiler writes no comparison for two types without equal values.
  # Empty lists and maps are equal whatever their types say about elements,
  # also inside of tuples, lists and maps.
  def every_pair do
    lefts = [
      [],
      [1],
      [:a],
      [[]],
      [[1]],
      %{},
      %{a: 1},
      %{a: []},
      {:a, []},
      {:a, [1]},
      {[], %{}},
      {1, 2.0},
      [1 | 2],
      :a,
      1,
      %{__struct__: Range, first: 1, last: 2, step: 1}
    ]

    rights = [
      [],
      ["x"],
      [1.0],
      [[]],
      [["x"]],
      %{},
      %{"a" => 1},
      %{a: "x"},
      %{a: %{}},
      %{a: []},
      {:a, []},
      {:a, ["x"]},
      {:b, []},
      {[], %{}},
      {%{}, []},
      {1.0, 2},
      [1.0 | 2],
      [1 | :b],
      "a",
      :a,
      1.0,
      1..2
    ]

    # Their types never have equal elements, and both can be empty.
    for limit <- [0, 9] do
      numbers = for number <- [1, 2], number > limit, do: number
      words = for word <- ["x", "yy"], byte_size(word) > limit, do: word
      number_map = Map.new(numbers, &{&1, &1})
      word_map = Map.new(numbers, &{&1, "x"})
      other_keys = Map.new(words, &{&1, 1})

      IO.puts(numbers == words)
      IO.puts(numbers === words)
      IO.puts({:ok, numbers} == {:ok, words})
      IO.puts([numbers] == [words])
      IO.puts(%{a: numbers} == %{a: words})
      IO.puts(number_map == word_map)
      IO.puts(number_map === other_keys)
      IO.puts({1, number_map} != {1, word_map})
      IO.puts({numbers, 1} == {words, "x"})
      IO.puts(numbers in [words])
    end

    for left <- lefts do
      IO.puts(for right <- rights, do: if(left == right, do: "=", else: "."))
      IO.puts(for right <- rights, do: if(left === right, do: "=", else: "."))
    end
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
