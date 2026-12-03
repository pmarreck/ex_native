defmodule ErlangQueueContract do
  def main do
    empty = :queue.new()
    first = :queue.from_list([1, 2, 3, 4])
    second = :queue.from_list([5, 6, 7])
    IO.inspect(empty)
    IO.inspect(first)
    IO.inspect(:queue.is_queue(first))
    IO.inspect(:queue.is_queue(:not_a_queue))
    IO.inspect(:queue.is_empty(empty))
    IO.inspect(:queue.is_empty(first))
    IO.inspect(:queue.len(first))
    IO.inspect(:queue.to_list(first))
    IO.inspect(:queue.reverse(first))
    IO.inspect(:queue.member(3, first))
    IO.inspect(:queue.member(1.0, first))
    IO.inspect(:queue.in(5, first))
    IO.inspect(:queue.in_r(0, first))
    IO.inspect(:queue.out(first))
    IO.inspect(:queue.out(empty))
    IO.inspect(:queue.out_r(second))
    IO.inspect(:queue.peek(first))
    IO.inspect(:queue.peek_r(first))
    IO.inspect(:queue.get(first))
    IO.inspect(:queue.get_r(first))
    IO.inspect(:queue.drop(first))
    IO.inspect(:queue.drop_r(first))
    IO.inspect(:queue.cons(0, first))
    IO.inspect(:queue.snoc(first, 5))
    IO.inspect(:queue.head(first))
    IO.inspect(:queue.tail(first))
    IO.inspect(:queue.last(first))
    IO.inspect(:queue.init(first))
    IO.inspect(:queue.daeh(first))
    IO.inspect(:queue.liat(first))
    IO.inspect(:queue.lait(first))
    IO.inspect(:queue.join(first, second))
    IO.inspect(:queue.split(3, first))
    IO.inspect(:queue.split(0, first))
    IO.inspect(:queue.split(4, first))
    IO.inspect(:queue.fold(fn value, acc -> [value | acc] end, [], first))
    IO.inspect(:queue.all(fn value -> value <= 4 end, first))
    IO.inspect(:queue.any(fn value ->
      IO.inspect({:any_visit, value})
      value == 3
    end, first))
    IO.inspect(:queue.filter(&expand_even/1, first))
    IO.inspect(:queue.filtermap(&replace_even/1, first))
    IO.inspect(:queue.delete(2, first))
    IO.inspect(:queue.delete_r(3, first))
    IO.inspect(:queue.delete_with(fn value -> value >= 2 end, first))
    IO.inspect(:queue.delete_with_r(fn value -> value <= 3 end, first))
    IO.inspect(empty_get())
    IO.inspect(bad_split(first))
    IO.inspect(bad_out())
    :ok
  end

  defp expand_even(value) do
    case rem(value, 2) do
      0 -> [value, -value]
      _ -> false
    end
  end

  defp replace_even(value) do
    case rem(value, 2) do
      0 -> {true, -value}
      _ -> false
    end
  end

  defp empty_get do
    try do
      :queue.get(:queue.new())
    catch
      :error, :empty -> :empty_error
    end
  end

  defp bad_out do
    try do
      :queue.out({[1 | :broken], []})
    rescue
      error in ArgumentError -> {:badarg, error.message}
    end
  end

  defp bad_split(queue) do
    try do
      :queue.split(-1, queue)
    rescue
      ArgumentError -> :badarg
    end
  end
end
