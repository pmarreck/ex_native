defmodule ExNative.Native.EnumFinite do

  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}
  alias ExNative.Native.EnumConsumers

  def to_list(enumerable), do: :lists.reverse(prepend(enumerable, []))

  def reduce(list, function) when is_list(list),
    do: reduce_or(list, function, fn -> :exnative_bif.empty_enumeration(:reduce_list) end)

  def reduce(enumerable, function),
    do: reduce_or(enumerable, function, fn -> :exnative_bif.empty_enumeration(:reduce) end)

  defp reduce_or(enumerable, function, empty) do
    result = EnumConsumers.reduce_while(enumerable, :empty, fn
      item, :empty -> {:cont, {:value, item}}
      item, {:value, acc} -> {:cont, {:value, function.(item, acc)}}
    end)

    case result do
      {:value, value} -> value
      :empty -> empty.()
    end
  end

  # These are for streams. The compiler writes a loop of its own for other
  # sources.
  def reduce(enumerable, initial, function) do
    EnumConsumers.reduce_while(enumerable, initial, fn item, acc -> {:cont, function.(item, acc)} end)
  end

  def map(enumerable, mapper) do
    :lists.reverse(reduce(enumerable, [], fn item, reversed -> [mapper.(item) | reversed] end))
  end

  def each(enumerable, action) do
    reduce(enumerable, :ok, fn item, _previous ->
      action.(item)
      :ok
    end)
  end

  def sum(enumerable), do: EnumConsumers.sum_by(enumerable, fn item -> item end)

  def filter(enumerable, predicate) do
    reversed = reduce(enumerable, [], fn item, kept ->
      case predicate.(item) do
        false -> kept
        nil -> kept
        _ -> [item | kept]
      end
    end)

    :lists.reverse(reversed)
  end

  def split_with(enumerable, predicate) do
    {kept, others} = reduce(enumerable, {[], []}, fn item, {kept, others} ->
      case predicate.(item) do
        false -> {kept, [item | others]}
        nil -> {kept, [item | others]}
        _ -> {[item | kept], others}
      end
    end)

    {:lists.reverse(kept), :lists.reverse(others)}
  end

  def find_index(enumerable, predicate) do
    {found, _position} = EnumConsumers.reduce_while(enumerable, {nil, 0}, fn item, {_none, position} ->
      case predicate.(item) do
        false -> {:cont, {nil, position + 1}}
        nil -> {:cont, {nil, position + 1}}
        _ -> {:halt, {position, position}}
      end
    end)

    found
  end

  def flat_map(enumerable, mapper) do
    :lists.reverse(reduce(enumerable, [], fn item, reversed -> prepend(mapper.(item), reversed) end))
  end

  def dedup(enumerable), do: dedup_by(enumerable, fn item -> item end)
  def uniq(enumerable), do: Enum.uniq_by(enumerable, fn item -> item end)
  def reverse(enumerable), do: prepend(enumerable, [])

  # Map.new/2
  def map_new(enumerable, mapper), do: :maps.from_list(map(enumerable, mapper))

  def join(enumerable), do: join(enumerable, "")
  def join(enumerable, separator), do: map_join(enumerable, separator, fn item -> item end)

  # Each item becomes text before the next one is read.
  def map_join(enumerable, separator, mapper) do
    texts = map(enumerable, fn item -> String.Chars.to_string(mapper.(item)) end)
    Enum.join(texts, separator)
  end

  def flat_map_reduce(enumerable, initial, function) do
    {acc, reversed} = EnumConsumers.reduce_while(enumerable, {initial, []}, fn item, {acc, reversed} ->
      case function.(item, acc) do
        {:halt, next} -> {:halt, {next, reversed}}
        {items, next} -> {:cont, {next, :lists.reverse(to_list(items), reversed)}}
      end
    end)

    {:lists.reverse(reversed), acc}
  end

  def concat(enumerables) do
    reversed = EnumConsumers.reduce_while(enumerables, [], fn enumerable, reversed ->
      {:cont, prepend(enumerable, reversed)}
    end)
    :lists.reverse(reversed)
  end

  def concat(left, right) do
    reversed = prepend(left, [])

    :lists.reverse(prepend(right, reversed))
  end

  def dedup_by(enumerable, mapper) do
    {_key, reversed} = EnumConsumers.reduce_while(enumerable, {nil, []}, fn item, {previous, reversed} ->
      key = mapper.(item)
      case reversed do
        [_ | _] when previous === key -> {:cont, {key, reversed}}
        _ -> {:cont, {key, [item | reversed]}}
      end
    end)

    :lists.reverse(reversed)
  end

  def drop(enumerable, count) when :erlang.andalso(is_integer(count), count < 0) do
    reversed = prepend(enumerable, [])
    :lists.reverse(discard_prefix(reversed, -count))
  end

  def drop(enumerable, count) when is_integer(count) do
    {_remaining, reversed} = EnumConsumers.reduce_while(enumerable, {count, []}, fn
      item, {0, reversed} -> {:cont, {0, [item | reversed]}}
      _item, {remaining, reversed} -> {:cont, {remaining - 1, reversed}}
    end)

    :lists.reverse(reversed)
  end

  defp discard_prefix(list, 0), do: list
  defp discard_prefix([], _count), do: []
  defp discard_prefix([_ | rest], count), do: discard_prefix(rest, count - 1)

  def drop_every(enumerable, 0), do: :lists.reverse(prepend(enumerable, []))
  def drop_every(_enumerable, 1), do: []

  def drop_every(enumerable, interval) when :erlang.andalso(is_integer(interval), interval > 1) do
    periodic(enumerable, interval, fn _item, output -> output end, fn item, output -> [item | output] end)
  end

  def take_every(_enumerable, 0), do: []

  def take_every(enumerable, interval) when :erlang.andalso(is_integer(interval), interval > 0) do
    periodic(enumerable, interval, fn item, output -> [item | output] end, fn _item, output -> output end)
  end

  def map_every(enumerable, 0, mapper) when is_function(mapper, 1),
    do: :lists.reverse(prepend(enumerable, []))

  def map_every(enumerable, interval, mapper)
      when :erlang.andalso(is_integer(interval), :erlang.andalso(interval > 0, is_function(mapper, 1))) do
    periodic(enumerable, interval, fn item, output -> [mapper.(item) | output] end, fn item, output -> [item | output] end)
  end

  defp periodic(enumerable, interval, selected, separate) do
    {_countdown, reversed} = EnumConsumers.reduce_while(enumerable, {0, []}, fn
      item, {0, output} -> {:cont, {interval - 1, selected.(item, output)}}
      item, {countdown, output} -> {:cont, {countdown - 1, separate.(item, output)}}
    end)

    :lists.reverse(reversed)
  end

  def intersperse(enumerable, separator), do: map_intersperse(enumerable, separator, fn item -> item end)

  def map_intersperse(enumerable, separator, mapper) when is_function(mapper, 1) do
    reversed = EnumConsumers.reduce_while(enumerable, [], fn
      item, [] -> {:cont, [mapper.(item)]}
      item, reversed -> {:cont, [mapper.(item), separator | reversed]}
    end)

    :lists.reverse(reversed)
  end

  def map_join(enumerable, mapper), do: Enum.map_join(enumerable, "", mapper)

  def map_reduce(enumerable, initial, mapper) when is_function(mapper, 2) do
    {reversed, acc} = EnumConsumers.reduce_while(enumerable, {[], initial}, fn item, {reversed, acc} ->
      {mapped, acc} = mapper.(item, acc)
      {:cont, {[mapped | reversed], acc}}
    end)

    {:lists.reverse(reversed), acc}
  end

  def reverse(enumerable, tail) when is_list(tail), do: prepend(enumerable, tail)
  def reverse(enumerable, tail), do: prepend(enumerable, :lists.reverse(prepend(tail, [])))

  def scan(enumerable, reducer) when is_function(reducer, 2) do
    reversed = EnumConsumers.reduce_while(enumerable, [], fn
      item, [] -> {:cont, [item]}
      item, [acc | _] = reversed -> {:cont, [reducer.(item, acc) | reversed]}
    end)

    :lists.reverse(reversed)
  end

  def scan(enumerable, initial, reducer) when is_function(reducer, 2) do
    {_acc, reversed} = EnumConsumers.reduce_while(enumerable, {initial, []}, fn item, {acc, reversed} ->
      next = reducer.(item, acc)
      {:cont, {next, [next | reversed]}}
    end)

    :lists.reverse(reversed)
  end

  def split_while(enumerable, predicate) when is_function(predicate, 1) do
    {_taking, left, right} = EnumConsumers.reduce_while(enumerable, {true, [], []}, fn
      item, {false, left, right} -> {:cont, {false, left, [item | right]}}
      item, {true, left, right} ->
        case predicate.(item) do
          false -> {:cont, {false, left, [item | right]}}
          nil -> {:cont, {false, left, [item | right]}}
          _ -> {:cont, {true, [item | left], right}}
        end
    end)

    {:lists.reverse(left), :lists.reverse(right)}
  end

  def unzip(enumerable) do
    {left, right} = EnumConsumers.reduce_while(enumerable, {[], []}, fn {a, b}, {left, right} ->
      {:cont, {[a | left], [b | right]}}
    end)

    {:lists.reverse(left), :lists.reverse(right)}
  end

  def with_index(enumerable), do: with_index(enumerable, 0)

  def with_index(enumerable, offset) when is_integer(offset),
    do: index(enumerable, offset, fn item, index -> {item, index} end)

  def with_index(enumerable, mapper) when is_function(mapper, 2),
    do: index(enumerable, 0, mapper)

  defp index(enumerable, offset, mapper) do
    {_index, reversed} = EnumConsumers.reduce_while(enumerable, {offset, []}, fn item, {index, reversed} ->
      {:cont, {index + 1, [mapper.(item, index) | reversed]}}
    end)

    :lists.reverse(reversed)
  end

  defp prepend(enumerable, tail) do
    EnumConsumers.reduce_while(enumerable, tail, fn item, tail -> {:cont, [item | tail]} end)
  end
end
