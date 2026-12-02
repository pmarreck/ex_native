defmodule ListTupleSorterCompare do
  def compare(a, b) when a < b, do: :lt
  def compare(a, b) when a > b, do: :gt
  def compare(_a, _b), do: :eq
end

defmodule ListTupleSorterContract do
  def main do
    items = [{2, :a}, {1, :b}, {2, :c}, {-1, :d}, {2, :e}]
    IO.inspect(List.keysort(items, 0, {:asc, ListTupleSorterCompare}))
    IO.inspect(List.keysort(items, 0, {:desc, ListTupleSorterCompare}))
  end
end
