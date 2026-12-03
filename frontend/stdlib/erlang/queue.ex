Code.require_file("../../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Erlang.Queue do
  import Kernel, except: [and: 2]
  import ExNative.Frontend.KernelConditionals, only: [and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, {:exnative_bif, :argument_error, 1}}

  # The front runs in pop order and the rear in the opposite order.
  def new, do: {[], []}

  def is_queue({rear, front}) when is_list(rear) and is_list(front), do: true
  def is_queue(_other), do: false

  def is_empty({[], []}), do: true
  def is_empty({rear, front}) when is_list(rear) and is_list(front), do: false
  def is_empty(_non_queue), do: badarg()

  def len({rear, front}) when is_list(rear) and is_list(front),
    do: length(rear) + length(front)
  def len(_non_queue), do: badarg()

  def from_list(list) when is_list(list) do
    {front, later} = :lists.split(div(length(list), 2), list)
    {:lists.reverse(later), front}
  end
  def from_list(_non_list), do: badarg()

  def to_list({rear, front}) when is_list(rear) and is_list(front),
    do: front ++ :lists.reverse(rear, [])
  def to_list(_non_queue), do: badarg()

  def reverse({rear, front}) when is_list(rear) and is_list(front), do: {front, rear}
  def reverse(_non_queue), do: badarg()

  defp flip({rear, front}), do: {front, rear}

  def member(value, {rear, front}) when is_list(rear) and is_list(front) do
    case :lists.member(value, front) do
      true -> true
      false -> :lists.member(value, rear)
    end
  end
  def member(_value, _non_queue), do: badarg()

  defp push_rear(value, {[only], []}), do: {[value], [only]}
  defp push_rear(value, {rear, front}) when is_list(rear) and is_list(front),
    do: {[value | rear], front}
  defp push_rear(_value, _non_queue), do: badarg()

  def unquote(:in)(value, queue), do: push_rear(value, queue)

  def in_r(value, queue), do: flip(push_rear(value, reverse(queue)))

  def out({[], []}), do: {:empty, new()}
  def out({[only], []}), do: {{:value, only}, new()}
  def out({[latest | rear], []}) do
    [oldest | next] = :lists.reverse(rear, [])
    {{:value, oldest}, {[latest], next}}
  end
  def out({rear, [oldest]}) when is_list(rear),
    do: {{:value, oldest}, rebalance_rear(rear)}
  def out({rear, [oldest | next]}) when is_list(rear),
    do: {{:value, oldest}, {rear, next}}
  def out(_non_queue), do: badarg()

  def out_r(queue) do
    case out(reverse(queue)) do
      {:empty, emptied} -> {:empty, emptied}
      {{:value, value}, remainder} -> {{:value, value}, flip(remainder)}
    end
  end

  defp rebalance_rear(rear) do
    {keep, move} = :lists.split(div(length(rear), 2), rear)
    {keep, :lists.reverse(move)}
  end

  def peek({[], []}), do: :empty
  def peek({rear, []}) when is_list(rear), do: {:value, :lists.last(rear)}
  def peek({rear, [first | _]}) when is_list(rear), do: {:value, first}
  def peek(_non_queue), do: badarg()

  def peek_r(queue), do: peek(reverse(queue))

  def get(queue) do
    case peek(queue) do
      {:value, value} -> value
      :empty -> :erlang.error(:empty)
    end
  end

  def get_r(queue), do: get(reverse(queue))

  def drop(queue) do
    case out(queue) do
      {{:value, _}, rest} -> rest
      {:empty, _} -> :erlang.error(:empty)
    end
  end

  def drop_r(queue), do: flip(drop(reverse(queue)))

  def cons(value, queue), do: in_r(value, queue)
  def head(queue), do: get(queue)
  def tail(queue), do: drop(queue)
  def snoc(queue, value), do: push_rear(value, queue)
  def last(queue), do: get_r(queue)
  def init(queue), do: drop_r(queue)
  def daeh(queue), do: get_r(queue)
  def liat(queue), do: drop_r(queue)
  def lait(queue), do: drop_r(queue)

  def join(left, right) do
    case {is_empty(left), is_empty(right)} do
      {true, _} -> right
      {_, true} -> left
      _ -> join_nonempty(left, right)
    end
  end

  defp join_nonempty({rear, front}, {last, next}),
    do: {last, front ++ :lists.reverse(rear, next)}

  def split(count, queue) when is_integer(count) and count >= 0 do
    case queue do
      {rear, front} when is_list(rear) and is_list(front) ->
        split_halves(count, rear, front)
      _ -> badarg()
    end
  end
  def split(_count, _queue), do: badarg()

  defp split_halves(0, rear, front), do: {new(), {rear, front}}
  defp split_halves(count, rear, front) do
    front_size = length(front)
    case count - front_size do
      before when before < 0 ->
        {first, remaining} = :lists.split(count, front)
        {split_front_queue(first), {rear, remaining}}
      0 ->
        {from_list(front), rebalance_rear(rear)}
      from_rear ->
        split_at_rear(length(rear) - from_rear, rear, front)
    end
  end

  defp split_front_queue([first | later]), do: {:lists.reverse(later), [first]}

  defp split_at_rear(remaining, _rear, _front) when remaining < 0, do: badarg()
  defp split_at_rear(0, rear, front), do: {{rear, front}, new()}
  defp split_at_rear(remaining, rear, front) do
    {last, first} = :lists.split(remaining, rear)
    {{first, front}, suffix_queue(last)}
  end

  defp suffix_queue([last | from_rear]), do: {[last], :lists.reverse(from_rear)}

  def fold(fun, acc, {rear, front})
      when is_function(fun, 2) and is_list(rear) and is_list(front) do
    :lists.foldr(fun, :lists.foldl(fun, acc, front), rear)
  end
  def fold(_fun, _acc, _non_queue), do: badarg()

  def all(fun, {rear, front})
      when is_function(fun, 1) and is_list(rear) and is_list(front) do
    case :lists.all(fun, front) do
      true -> :lists.all(fun, rear)
      false -> false
    end
  end
  def all(_fun, _non_queue), do: badarg()

  def any(fun, {rear, front})
      when is_function(fun, 1) and is_list(rear) and is_list(front) do
    case :lists.any(fun, front) do
      true -> true
      false -> :lists.any(fun, rear)
    end
  end
  def any(_fun, _non_queue), do: badarg()

  def filter(fun, {rear, front})
      when is_function(fun, 1) and is_list(rear) and is_list(front) do
    first = :lists.flatmap(fn value -> expanded(fun, value) end, front)
    last = :lists.flatmap(fn value -> expanded(fun, value) end, :lists.reverse(rear))
    balance_filtered(:lists.reverse(last), first)
  end
  def filter(_fun, _non_queue), do: badarg()

  defp expanded(fun, value) do
    case fun.(value) do
      true -> [value]
      false -> []
      values when is_list(values) -> values
    end
  end

  def filtermap(fun, {rear, front})
      when is_function(fun, 1) and is_list(rear) and is_list(front) do
    first = :lists.filtermap(fun, front)
    last = :lists.filtermap(fun, :lists.reverse(rear))
    balance_filtered(:lists.reverse(last), first)
  end
  def filtermap(_fun, _non_queue), do: badarg()

  defp balance_filtered(rear, []), do: rebalance_rear(rear)
  defp balance_filtered([], front), do: from_list(front)
  defp balance_filtered(rear, front), do: {rear, front}

  def delete(value, queue), do: delete_with(fn candidate -> candidate === value end, queue)

  def delete_r(value, queue),
    do: delete_with_r(fn candidate -> candidate === value end, queue)

  def delete_with(fun, {rear, front} = queue)
      when is_function(fun, 1) and is_list(rear) and is_list(front) do
    case remove_first(fun, front, []) do
      {:removed, []} -> rebalance_rear(rear)
      {:removed, first} -> {rear, first}
      :absent -> remove_from_rear(fun, rear, front, queue)
    end
  end
  def delete_with(_fun, _non_queue), do: badarg()

  def delete_with_r(fun, queue), do: flip(delete_with(fun, reverse(queue)))

  defp remove_from_rear(fun, rear, front, queue) do
    case remove_first(fun, :lists.reverse(rear), []) do
      {:removed, []} -> from_list(front)
      {:removed, last} -> {:lists.reverse(last), front}
      :absent -> queue
    end
  end

  defp remove_first(_fun, [], _prefix), do: :absent
  defp remove_first(fun, [candidate | rest], prefix) do
    case fun.(candidate) do
      true -> {:removed, :lists.reverse(prefix, rest)}
      false -> remove_first(fun, rest, [candidate | prefix])
    end
  end

  defp badarg, do: :exnative_bif.argument_error("")
end
