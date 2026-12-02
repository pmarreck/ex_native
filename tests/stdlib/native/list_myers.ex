defmodule ListMyersContract do
  def main do
    lists = Enum.map(System.argv(), &String.to_charlist/1)

    for left <- lists, right <- lists do
      IO.inspect(List.myers_difference(left, right))
    end

    IO.inspect(List.myers_difference([], []))
    IO.inspect(List.myers_difference([1, :same, {:tuple, 2}], [1.0, :same, {:tuple, 3}]))
    IO.inspect(List.myers_difference(["same", "right"], ["left", "same"]))

    left = Enum.map(Range.new(1, 1000), & &1)
    right = Enum.map(Range.new(1001, 2000), & &1)
    [{:del, removed}, {:ins, added}] = List.myers_difference(left, right)
    IO.inspect({length(removed), length(added), Enum.sum(removed), Enum.sum(added)})

    list = Enum.map(Range.new(1, 70_000), & &1)
    [{:eq, equal}] = List.myers_difference(list, list)
    IO.inspect({length(equal), Enum.sum(equal)})
  end
end
