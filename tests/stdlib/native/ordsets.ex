defmodule ErlangOrdsetsContract do
  def main do
    IO.inspect(:ordsets.new())
    IO.inspect(:ordsets.from_list([3, -2, 1, 3, 0, 1]))
    IO.inspect(:ordsets.from_list([2.0, 1, 2, 1.0]))
    IO.inspect(:ordsets.to_list([:a, :b]))
    IO.inspect(:ordsets.size([:a, :b]))
    IO.inspect(:ordsets.is_empty([]))
    IO.inspect(:ordsets.is_empty([:a]))
    IO.inspect(:ordsets.is_set([:a, :b]))
    IO.inspect(:ordsets.is_set([:b, :a]))
    IO.inspect(:ordsets.is_set([1, 1.0]))
    IO.inspect(:ordsets.is_equal([1.0], [1]))
    IO.inspect(:ordsets.is_equal([1, 2], [1, 3]))
    IO.inspect(:ordsets.is_element(2, [1, 2, 3]))
    IO.inspect(:ordsets.is_element(2.0, [1, 2, 3]))
    IO.inspect(:ordsets.is_element(5, [1, 2, 3]))
    IO.inspect(:ordsets.add_element(2, [1, 3]))
    IO.inspect(:ordsets.add_element(1, [1.0]))
    IO.inspect(:ordsets.add_element(4, [1, 3]))
    IO.inspect(:ordsets.del_element(2, [1, 2, 3]))
    IO.inspect(:ordsets.del_element(1.0, [1, 2]))
    IO.inspect(:ordsets.del_element(4, [1, 3]))
    IO.inspect(:ordsets.union([[1, 3], [2, 3], [0, 4]]))
    IO.inspect(:ordsets.union([], [1, 7]))
    IO.inspect(:ordsets.union([1, 3], [0, 3, 4]))
    IO.inspect(:ordsets.union([1.0], [1]))
    IO.inspect(:ordsets.union([1], [0, 1.0]))
    IO.inspect(:ordsets.union([[1], [0, 1.0], [1.0, :a]]))
    IO.inspect(:ordsets.intersection([[1, 3, 4], [1, 2, 3], [0, 1, 4]]))
    IO.inspect(:ordsets.intersection([1, 3, 4], [0, 3, 4]))
    IO.inspect(:ordsets.intersection([1.0], [1]))
    IO.inspect(:ordsets.intersection([1], [0, 1.0]))
    IO.inspect(:ordsets.intersection([1], []))
    IO.inspect(:ordsets.subtract([1, 2, 3], [0, 3, 4]))
    IO.inspect(:ordsets.subtract([1, 2], [1.0]))
    IO.inspect(:ordsets.is_subset([], [1, 3]))
    IO.inspect(:ordsets.is_subset([2, 3], [1, 2, 3]))
    IO.inspect(:ordsets.is_subset([3, 4], [1, 2, 3]))
    IO.inspect(:ordsets.is_disjoint([1, 3], [2, 4]))
    IO.inspect(:ordsets.is_disjoint([1.0, 3.0], [0, 1]))
    IO.inspect(:ordsets.fold(fn x, acc -> [x | acc] end, [], [1, 2, 3]))
    IO.inspect(:ordsets.filter(fn x -> rem(x, 2) == 0 end, [1, 2, 3, 4]))
    IO.inspect(:ordsets.map(fn x -> -div(x, 2) end, [1, 2, 3, 4]))
    IO.inspect(:ordsets.filtermap(&replace_even/1, [1, 2, 3, 4]))
    IO.inspect(empty_intersection())
    :ok
  end

  defp empty_intersection do
    try do
      :ordsets.intersection([])
    rescue
      FunctionClauseError -> :function_clause
    end
  end

  defp replace_even(value) do
    case rem(value, 2) do
      0 -> {true, -value}
      _ -> false
    end
  end
end
