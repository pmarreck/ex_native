Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Enumerable do
  import Kernel, except: [if: 2, and: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2]

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def count(%MapSet{map: items}), do: {:ok, map_size(items)}
  def count(list) when is_list(list), do: {:ok, length(list)}

  def count(map) when is_map(map),
    do: :exnative_bif.enumerable_count(map, &count_map/1, &count_range/1)

  def count(fun) when is_function(fun), do: {:error, Enumerable.Function}

  def count(value) when is_atom(value) or is_number(value) or is_binary(value),
    do: undefined(value)

  defp count_map(map), do: {:ok, map_size(map)}

  defp count_range(%Range{first: first, last: last, step: step}),
    do: {:ok, size(first, last, step)}

  def member?(%MapSet{map: items}, value), do: {:ok, :erlang.is_map_key(value, items)}
  def member?(list, value) when is_list(list), do: {:ok, :lists.member(value, list)}

  def member?(map, value) when is_map(map),
    do: :exnative_bif.enumerable_member(map, value, &member_in_map?/2, &member_in_range?/2)

  def member?(fun, _value) when is_function(fun), do: {:error, Enumerable.Function}

  def member?(value, _item) when is_atom(value) or is_number(value) or is_binary(value),
    do: undefined(value)

  defp member_in_range?(%Range{first: first, last: last, step: step}, value)
       when is_integer(value) do
    {:ok, inside?(value, first, last, step) and rem(value - first, step) == 0}
  end

  defp member_in_range?(%Range{}, _value), do: {:ok, false}

  defp member_in_map?(map, {key, value}) do
    case :maps.find(key, map) do
      {:ok, ^value} -> {:ok, true}
      _ -> {:ok, false}
    end
  end

  defp member_in_map?(_map, _value), do: {:ok, false}

  def slice(%MapSet{map: items}), do: {:ok, map_size(items), &MapSet.to_list/1}
  def slice([]), do: {:ok, 0, fn _offset, _amount, _stride -> [] end}
  def slice(list) when is_list(list), do: {:error, Enumerable.List}

  def slice(map) when is_map(map),
    do: :exnative_bif.enumerable_slice(map, &slice_map/1, &slice_range/1)

  def slice(fun) when is_function(fun), do: {:error, Enumerable.Function}

  def slice(value) when is_atom(value) or is_number(value) or is_binary(value),
    do: undefined(value)

  defp slice_map(map), do: {:ok, map_size(map), &:maps.to_list/1}

  defp slice_range(%Range{first: first, last: last, step: step}) do
    {:ok, size(first, last, step),
     fn offset, amount, stride when amount > 0 ->
       slice_from(first + offset * step, amount, step * stride, [])
     end}
  end

  def reduce(%MapSet{} = set, command, reducer),
    do: reduce_items(MapSet.to_list(set), command, reducer)

  def reduce(list, command, reducer) when is_list(list),
    do: reduce_items(list, command, reducer)

  def reduce(map, command, reducer) when is_map(map),
    do: :exnative_bif.enumerable_reduce(map, command, reducer, &reduce_map/3, &reduce_range/3, &reduce_stream/3)

  def reduce(fun, command, reducer) when is_function(fun, 2) do
    :exnative_bif.enumerable_function_reduce(
      fun, command, reducer, &reduce_resource/5, &reduce_iterate/4, &reduce_unfold/4
    )
  end

  def reduce(value, _command, _reducer) when is_atom(value) or is_number(value) or is_binary(value),
    do: undefined(value)

  defp undefined(value),
    do: :erlang.error(%Protocol.UndefinedError{protocol: Enumerable, value: value})

  defp reduce_map(map, command, reducer), do: reduce_items(:maps.to_list(map), command, reducer)

  defp reduce_range(%Range{first: first, last: last, step: step}, command, reducer),
    do: reduce_from(first, last, step, command, reducer)

  defp reduce_stream(%Stream{enum: source, funs: [{mapper}]}, command, reducer)
       when is_function(mapper, 1) do
    reduce(source, command, fn item, acc -> reducer.(mapper.(item), acc) end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:each, action}]}, command, reducer)
       when is_function(action, 1) do
    reduce(source, command, fn item, acc ->
      action.(item)
      reducer.(item, acc)
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:dedup}]}, command, reducer),
    do: reduce_distinct_neighbors(source, command, reducer, fn item -> item end)

  defp reduce_stream(%Stream{enum: source, funs: [{:dedup, mapper}]}, command, reducer)
       when is_function(mapper, 1),
       do: reduce_distinct_neighbors(source, command, reducer, mapper)

  defp reduce_stream(%Stream{enum: source, funs: [{:uniq}]}, command, reducer),
    do: reduce_first_keys(source, command, reducer, fn item -> item end)

  defp reduce_stream(%Stream{enum: source, funs: [{:uniq, mapper}]}, command, reducer)
       when is_function(mapper, 1),
       do: reduce_first_keys(source, command, reducer, mapper)

  defp reduce_stream(%Stream{enum: source, funs: [{:filter, predicate}]}, command, reducer)
       when is_function(predicate, 1) do
    reduce(source, command, fn item, acc ->
      if predicate.(item), do: reducer.(item, acc), else: {:cont, acc}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:reject, predicate}]}, command, reducer)
       when is_function(predicate, 1) do
    reduce(source, command, fn item, acc ->
      if predicate.(item), do: {:cont, acc}, else: reducer.(item, acc)
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:take_while, predicate}]}, command, reducer)
       when is_function(predicate, 1) do
    reduce(source, command, fn item, acc ->
      if predicate.(item), do: reducer.(item, acc), else: {:halt, acc}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:drop_while, predicate}]}, command, reducer)
       when is_function(predicate, 1) do
    reduce_with_state(source, command, reducer, true, fn
      item, false -> {:emit, item, false}
      item, true ->
        if predicate.(item), do: {:skip, true}, else: {:emit, item, false}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:drop, amount}]}, command, reducer)
       when is_integer(amount) and amount >= 0 do
    reduce_with_state(source, command, reducer, amount, fn
      item, 0 -> {:emit, item, 0}
      _item, remaining -> {:skip, remaining - 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:drop, amount}]}, command, reducer)
       when is_integer(amount) do
    limit = -amount
    reduce_with_state(source, command, reducer, {0, [], []}, fn
      item, {size, front, back} when size < limit ->
        {:skip, {size + 1, front, [item | back]}}
      item, {size, [oldest | front], back} ->
        {:emit, oldest, {size, front, [item | back]}}
      item, {size, [], back} ->
        [oldest | front] = :lists.reverse(back)
        {:emit, oldest, {size, front, [item]}}
    end)
  end

  defp reduce_stream(%Stream{funs: [{:take, 0}]}, command, reducer),
    do: reduce_items([], command, reducer)

  defp reduce_stream(%Stream{enum: source, funs: [{:take, amount}]}, {command, acc}, reducer)
       when is_integer(amount) and amount > 0 do
    result = reduce(source, {command, {amount, acc}}, fn item, {remaining, acc} ->
      {next, acc} = reducer.(item, acc)
      if remaining == 1, do: {:halt, {0, acc}}, else: {next, {remaining - 1, acc}}
    end)

    forward_stream_result(result)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:index, offset}]}, command, reducer)
       when is_integer(offset) do
    reduce_with_state(source, command, reducer, offset, fn item, index ->
      {:emit, {item, index}, index + 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:index, mapper}]}, command, reducer)
       when is_function(mapper, 2) do
    reduce_with_state(source, command, reducer, 0, fn item, index ->
      {:emit, mapper.(item, index), index + 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:delegated}]}, command, reducer)
       when is_function(source, 2),
       do: reduce(source, command, reducer)

  defp reduce_stream(%Stream{funs: [{:take_every, 0}]}, command, reducer),
    do: reduce_items([], command, reducer)

  defp reduce_stream(%Stream{enum: source, funs: [{:drop_every, 0}]}, command, reducer),
    do: reduce(source, command, reducer)

  defp reduce_stream(%Stream{enum: source, funs: [{:map_every, 0, _mapper}]}, command, reducer),
    do: reduce(source, command, reducer)

  defp reduce_stream(%Stream{enum: source, funs: [{:drop_every, amount}]}, command, reducer)
       when is_integer(amount) and amount > 0 do
    reduce_with_state(source, command, reducer, 0, fn
      _item, 0 -> {:skip, amount - 1}
      item, remaining -> {:emit, item, remaining - 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:take_every, amount}]}, command, reducer)
       when is_integer(amount) and amount > 0 do
    reduce_with_state(source, command, reducer, 0, fn
      item, 0 -> {:emit, item, amount - 1}
      _item, remaining -> {:skip, remaining - 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:map_every, amount, mapper}]}, command, reducer)
       when is_integer(amount) and amount > 0 and is_function(mapper, 1) do
    reduce_with_state(source, command, reducer, 0, fn
      item, 0 -> {:emit, mapper.(item), amount - 1}
      item, remaining -> {:emit, item, remaining - 1}
    end)
  end

  defp reduce_stream(%Stream{enum: source, funs: [{:scan, step}]}, command, reducer)
       when is_function(step, 2),
       do: scan_stream(source, command, reducer, [], step)

  defp reduce_stream(%Stream{enum: source, funs: [{:scan, initial, step}]}, command, reducer)
       when is_function(step, 2),
       do: scan_stream(source, command, reducer, [initial], step)

  defp reduce_distinct_neighbors(source, command, reducer, mapper) do
    reduce_with_state(source, command, reducer, [], fn item, previous ->
      key = mapper.(item)
      case previous do
        [last] when last === key -> {:skip, previous}
        _ -> {:emit, item, [key]}
      end
    end)
  end

  defp reduce_first_keys(source, command, reducer, mapper) do
    reduce_with_state(source, command, reducer, %{}, fn item, seen ->
      key = mapper.(item)
      case :erlang.is_map_key(key, seen) do
        true -> {:skip, seen}
        false -> {:emit, item, :maps.put(key, true, seen)}
      end
    end)
  end

  defp scan_stream(source, command, reducer, initial, step) do
    reduce_with_state(source, command, reducer, initial, fn
      item, [] -> {:emit, item, [item]}
      item, [previous] ->
        value = step.(item, previous)
        {:emit, value, [value]}
    end)
  end

  defp reduce_with_state(source, {command, acc}, reducer, initial, step) do
    result = reduce(source, {command, {initial, acc}}, fn item, {state, acc} ->
      case step.(item, state) do
        {:skip, state} ->
          {:cont, {state, acc}}
        {:emit, output, state} ->
          {command, acc} = reducer.(output, acc)
          {command, {state, acc}}
      end
    end)

    forward_stream_result(result)
  end

  defp forward_stream_result({:suspended, {state, acc}, continue}) do
    {:suspended, acc, fn {command, acc} ->
      forward_stream_result(continue.({command, {state, acc}}))
    end}
  end

  defp forward_stream_result({command, {_state, acc}}), do: {command, acc}

  defp reduce_resource(start, next, finish, command, reducer) do
    consume_resource(start.(), [], command, reducer, next, finish)
  end

  defp consume_resource(state, _pending, {:halt, accumulator}, _reducer, _next, finish) do
    finish.(state)
    {:halted, accumulator}
  end

  defp consume_resource(state, pending, {:suspend, accumulator}, reducer, next, finish) do
    {:suspended, accumulator, fn command -> consume_resource(state, pending, command, reducer, next, finish) end}
  end

  defp consume_resource(state, [item | rest], {:cont, accumulator}, reducer, next, finish) do
    command = :exnative_bif.on_error(fn -> reducer.(item, accumulator) end, fn -> finish.(state) end)
    consume_resource(state, rest, command, reducer, next, finish)
  end

  defp consume_resource(state, [], {:cont, accumulator} = command, reducer, next, finish) do
    case :exnative_bif.on_error(fn -> next.(state) end, fn -> finish.(state) end) do
      {:halt, last} ->
        finish.(last)
        {:halted, accumulator}

      {value, successor} when is_atom(value) or is_number(value) or is_binary(value) ->
        # The resource has already advanced when its batch fails to enumerate.
        finish.(successor)
        undefined(value)

      {items, successor} ->
        consume_resource(successor, items, command, reducer, next, finish)
    end
  end

  defp reduce_iterate(initial, advance, command, reducer) do
    iterate_item(initial, advance, true, command, reducer)
  end

  defp iterate_item(_item, _advance, _first, {:halt, acc}, _reducer), do: {:halted, acc}

  defp iterate_item(item, advance, first, {:suspend, acc}, reducer) do
    {:suspended, acc, fn command -> iterate_item(item, advance, first, command, reducer) end}
  end

  defp iterate_item(item, advance, first, {:cont, acc}, reducer) do
    value = if first, do: item, else: advance.(item)
    iterate_item(value, advance, false, reducer.(value, acc), reducer)
  end

  defp reduce_unfold(_state, _next, {:halt, acc}, _reducer), do: {:halted, acc}

  defp reduce_unfold(state, next, {:suspend, acc}, reducer) do
    {:suspended, acc, fn command -> reduce_unfold(state, next, command, reducer) end}
  end

  defp reduce_unfold(state, next, {:cont, acc}, reducer) do
    case next.(state) do
      nil -> {:done, acc}
      {item, successor} -> reduce_unfold(successor, next, reducer.(item, acc), reducer)
    end
  end

  defp reduce_items(_list, {:halt, acc}, _reducer), do: {:halted, acc}

  defp reduce_items(list, {:suspend, acc}, reducer),
    do: {:suspended, acc, fn command -> reduce_items(list, command, reducer) end}

  defp reduce_items([], {:cont, acc}, _reducer), do: {:done, acc}

  defp reduce_items([item | rest], {:cont, acc}, reducer),
    do: reduce_items(rest, reducer.(item, acc), reducer)

  defp reduce_from(_item, _last, _step, {:halt, acc}, _reducer), do: {:halted, acc}

  defp reduce_from(item, last, step, {:suspend, acc}, reducer),
    do: {:suspended, acc, fn command -> reduce_from(item, last, step, command, reducer) end}

  defp reduce_from(item, last, step, {:cont, acc}, reducer) do
    if inside?(item, item, last, step) do
      reduce_from(item + step, last, step, reducer.(item, acc), reducer)
    else
      {:done, acc}
    end
  end

  defp inside?(value, first, last, step) when step > 0, do: first <= value and value <= last
  defp inside?(value, first, last, _step), do: first >= value and value >= last

  defp size(first, last, step) do
    if inside?(first, first, last, step), do: div(last - first, step) + 1, else: 0
  end

  defp slice_from(_value, 0, _step, values), do: Enum.reverse(values)

  defp slice_from(value, amount, step, values),
    do: slice_from(value + step, amount - 1, step, [value | values])
end
