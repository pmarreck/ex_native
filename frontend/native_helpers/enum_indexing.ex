defmodule ExNative.Native.EnumIndexing do
  @moduledoc false

  def at(enumerable, index), do: at(enumerable, index, nil)

  def at(enumerable, index, fallback) do
    case fetch(enumerable, index) do
      :error -> fallback
      {:ok, value} -> value
    end
  end

  defp fetch(enumerable, index) when is_integer(index) do
    case slice_count(enumerable, index, 1, :strict) do
      [] -> :error
      [value] -> {:ok, value}
    end
  end

  def fetch!(enumerable, index) do
    case fetch(enumerable, index) do
      {:ok, value} -> value
      :error -> :erlang.error(%Enum.OutOfBoundsError{index: index, enumerable: enumerable})
    end
  end

  def slice(_enumerable, index, 0) when is_integer(index), do: []

  def slice(enumerable, index, amount)
      when :erlang.andalso(is_integer(index), :erlang.andalso(is_integer(amount), amount > 0)),
      do: slice_count(enumerable, index, amount, :clamp)

  defp slice_count(enumerable, index, amount, policy) do
    case Enumerable.slice(enumerable) do
      {:ok, size, reader} -> from_reader(enumerable, reader, size, start_index(index, size, policy), amount, 1)
      {:error, _implementation} -> slice_without_count(enumerable, index, amount, policy)
    end
  end

  defp slice_without_count(enumerable, index, amount, _policy) when index >= 0,
    do: read_items(enumerable, index, amount, 1)

  defp slice_without_count(enumerable, index, amount, policy) do
    items = collect(enumerable)
    first = start_index(index, length(items), policy)
    case first < 0 do
      true -> []
      false -> read_items(items, first, amount, 1)
    end
  end

  defp start_index(index, size, :strict), do: relative(index, size)
  defp start_index(index, size, :clamp), do: max(0, relative(index, size))

  def slice(enumerable, %Range{first: first, last: last, step: stride}) when stride > 0 do
    case Enumerable.slice(enumerable) do
      {:ok, size, reader} ->
        {from, to} = range_bounds(first, last, size)
        from_reader(enumerable, reader, size, from, count_steps(from, to, stride), stride)

      {:error, _implementation} ->
        extract_indices(enumerable, first, last, stride)
    end
  end

  def slice(enumerable, %Range{first: first, last: last}) do
    items = collect(enumerable)
    {from, to} = range_bounds(first, last, length(items))
    read_items(items, from, count_steps(from, to, 1), 1)
  end

  defp extract_indices(enumerable, first, last, stride) when :erlang.andalso(first >= 0, last >= 0),
    do: read_items(enumerable, first, count_steps(first, last, stride), stride)

  defp extract_indices(enumerable, first, last, stride) do
    items = collect(enumerable)
    {from, to} = range_bounds(first, last, length(items))
    read_items(items, from, count_steps(from, to, stride), stride)
  end

  defp range_bounds(first, last, size), do: {max(0, relative(first, size)), min(size - 1, relative(last, size))}
  defp relative(index, size) when index < 0, do: size + index
  defp relative(index, _size), do: index
  defp count_steps(first, last, _stride) when last < first, do: 0
  defp count_steps(first, last, stride), do: div(last - first, stride) + 1

  defp from_reader(_enumerable, _reader, size, first, amount, _stride)
       when :erlang.orelse(first < 0, :erlang.orelse(first >= size, amount == 0)),
       do: []

  defp from_reader(enumerable, reader, size, first, amount, stride) do
    readable = min(amount, count_steps(first, size - 1, stride))
    read_slice(reader, enumerable, first, readable, stride)
  end

  defp read_slice(reader, _enumerable, first, amount, stride) when is_function(reader, 3),
    do: reader.(first, amount, stride)

  defp read_slice(reader, enumerable, first, amount, stride) when is_function(reader, 1),
    do: read_items(reader.(enumerable), first, amount, stride)

  defp read_slice(reader, _enumerable, first, amount, stride) when is_function(reader, 2),
    do: read_items(reader.(first, (amount - 1) * stride + 1), 0, amount, stride)

  defp read_items(_enumerable, _first, 0, _stride), do: []

  defp read_items(enumerable, first, amount, stride) do
    {_status, {_skip, _remaining, reversed}} =
      Enumerable.reduce(enumerable, {:cont, {first, amount, []}}, fn
        value, {0, 1, acc} -> {:halt, {0, 0, [value | acc]}}
        value, {0, remaining, acc} -> {:cont, {stride - 1, remaining - 1, [value | acc]}}
        _value, {skip, remaining, acc} -> {:cont, {skip - 1, remaining, acc}}
      end)

    :lists.reverse(reversed)
  end

  def split(enumerable, count) when is_integer(count) do
    items = collect(enumerable)
    size = length(items)
    index = min(size, max(0, relative(count, size)))
    :lists.split(index, items)
  end

  def reverse_slice(enumerable, start, amount)
      when :erlang.andalso(is_integer(start), :erlang.andalso(start >= 0, :erlang.andalso(is_integer(amount), amount >= 0))) do
    items = collect(enumerable)
    size = length(items)
    start = min(start, size)
    {prefix, rest} = :lists.split(start, items)
    {middle, suffix} = :lists.split(min(amount, size - start), rest)
    prefix ++ :lists.reverse(middle, suffix)
  end

  defp collect(enumerable) do
    {_status, reversed} = Enumerable.reduce(enumerable, {:cont, []}, fn value, acc -> {:cont, [value | acc]} end)
    :lists.reverse(reversed)
  end
end

defmodule ExNative.Std.Enum.OutOfBoundsError do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def message(%{message: message}) when is_binary(message), do: message

  def message(%{index: index, enumerable: enumerable}) do
    <<"out of bounds error", position(index)::binary, traversed(enumerable)::binary>>
  end

  defp position(nil), do: ""
  defp position(false), do: ""
  defp position(index), do: <<" at position ", :erlang.integer_to_binary(index)::binary>>

  defp traversed(nil), do: ""
  defp traversed(false), do: ""
  defp traversed(enumerable),
    do: <<" when traversing enumerable ", :exnative_bif.inspect_enumerable(enumerable)::binary>>
end
