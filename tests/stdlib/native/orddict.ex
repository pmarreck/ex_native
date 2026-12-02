defmodule ErlangOrddictContract do
  def main do
    first = [{:a, 1}, {:d, 4}, {:f, 6}]
    second = [{:b, 2}, {:d, 40}, {:g, 7}]
    IO.inspect(:orddict.new())
    IO.inspect(:orddict.from_list([{:c, 3}, {:a, 1}, {:a, 10}, {:b, 2}]))
    IO.inspect(:orddict.from_list([{1.0, :earlier}, {1, :later}]))
    IO.inspect(:orddict.to_list(first))
    IO.inspect(:orddict.size(first))
    IO.inspect(:orddict.is_empty([]))
    IO.inspect(:orddict.is_empty(first))
    IO.inspect(:orddict.fetch(:f, first))
    IO.inspect(:orddict.find(:f, first))
    IO.inspect(:orddict.find(:e, first))
    IO.inspect(:orddict.find(1.0, [{1, :value}]))
    IO.inspect(:orddict.is_key(:a, first))
    IO.inspect(:orddict.is_key(:z, first))
    IO.inspect(:orddict.fetch_keys(first))
    IO.inspect(:orddict.store(:e, 5, first))
    IO.inspect(:orddict.store(:z, 26, first))
    IO.inspect(:orddict.store(1.0, :replacement, [{1, :value}]))
    IO.inspect(:orddict.take(:d, first))
    IO.inspect(:orddict.take(:e, first))
    IO.inspect(:orddict.erase(:d, first))
    IO.inspect(:orddict.erase(:e, first))
    IO.inspect(:orddict.append_list(:a, [:d, :e], [{:a, [:b, :c]}]))
    IO.inspect(:orddict.append(:a, 3, [{:a, [1, 2]}]))
    IO.inspect(:orddict.append(:b, 5, [{:a, [1, 2]}]))
    IO.inspect(:orddict.update(:d, fn value -> value * 2 end, first))
    IO.inspect(:orddict.update(:e, fn value -> value + 1 end, 100, first))
    IO.inspect(:orddict.update(:d, fn value -> value + 1 end, 100, first))
    IO.inspect(:orddict.update_counter(:f, -4, first))
    IO.inspect(:orddict.update_counter(:g, 7, first))
    IO.inspect(:orddict.fold(fn key, value, acc -> [{key, value} | acc] end, [], first))
    IO.inspect(:orddict.filter(fn _key, value -> value >= 4 end, first))
    IO.inspect(:orddict.map(fn _key, value -> value * 2 end, first))
    IO.inspect(:orddict.merge(fn _key, left, right -> left * 10 + right end, first, second))
    IO.inspect(:orddict.merge(&describe_conflict/3, [{1, :left}], [{0, :prefix}, {1.0, :right}]))
    IO.inspect(missing_key())
    IO.inspect(append_to_nonlist(:non_list))
    IO.inspect(append_to_nonlist([1 | :improper]))
    :ok
  end

  defp describe_conflict(key, left, right), do: {key, left, right}

  defp append_to_nonlist(previous) do
    try do
      :orddict.append(:key, 1, [{:key, previous}])
    rescue
      error in ArgumentError -> {:badarg, error.message}
    end
  end

  defp missing_key do
    try do
      :orddict.fetch(:missing, [{:a, 1}])
    rescue
      FunctionClauseError -> :function_clause
    end
  end
end
