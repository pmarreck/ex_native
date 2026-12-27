defmodule ExNative.Native.EnumRandom do
  @moduledoc false
  @compile {:no_warn_undefined, :exnative_bif}

  def random([]), do: :exnative_bif.empty_enumeration(:random_list)

  def random(list) when is_list(list),
    do: item_at(list, draw(length(list)))

  # Elixir raises for an empty range in a clause of its own.
  def random(%Range{} = range) do
    case pick(range) do
      [] -> :exnative_bif.empty_enumeration(:random_range)
      [item] -> item
    end
  end

  def random(source) do
    case pick(source) do
      [] -> :exnative_bif.empty_enumeration(:random)
      [item] -> item
    end
  end

  defp pick(source) do
    case Enumerable.slice(source) do
      {:ok, 0, _} -> []
      {:ok, size, reader} when is_function(reader, 1) ->
        list = reader.(source)
        [item_at(list, draw(size))]
      {:ok, size, reader} when is_function(reader, 3) -> reader.(draw(size), 1, 1)
      {:error, _} -> take_random(source, 1)
    end
  end

  def take_random(_source, 0), do: []
  def take_random([], _count), do: []

  def take_random(source, 1) do
    {_status, {_index, _next, _weight, items}} =
      Enumerable.reduce(source, {:cont, {0, 0, 1.0, []}}, fn
        item, {index, index, weight, _} ->
          {next, weight} = advance(index, weight, 1)
          {:cont, {index + 1, next, weight, [item]}}

        _, {index, next, weight, items} ->
          {:cont, {index + 1, next, weight, items}}
      end)
    items
  end

  def take_random(source, count) when :erlang.andalso(is_integer(count), count > 1) do
    {_status, {size, _, _, sample}} =
      Enumerable.reduce(source, {:cont, {0, count - 1, 1.0, %{}}}, fn
        item, {index, next, weight, sample} when index < count ->
          slot = first_slot(index)
          sample = insert(sample, index, slot, item)
          {next, weight} = case index == next do
            true -> advance(index, weight, count)
            false -> {next, weight}
          end
          {:cont, {index + 1, next, weight, sample}}

        item, {index, index, weight, sample} ->
          slot = draw(count)
          {next, weight} = advance(index, weight, count)
          {:cont, {index + 1, next, weight, Map.put(sample, slot, item)}}

        _, {index, next, weight, sample} ->
          {:cont, {index + 1, next, weight, sample}}
      end)

    collect(sample, min(count, size), [])
  end

  defp draw(bound), do: :rand.uniform(bound) - 1

  defp item_at([head | _], 0), do: head
  defp item_at([_ | tail], offset), do: item_at(tail, offset - 1)

  defp first_slot(0), do: 0
  defp first_slot(index), do: draw(index + 1)

  defp insert(sample, index, index, item), do: Map.put(sample, index, item)

  defp insert(sample, index, slot, item) do
    moved = Map.get(sample, slot, item)
    Map.put(Map.put(sample, index, moved), slot, item)
  end

  defp advance(index, weight, count) do
    weight = weight * :math.exp(:math.log(:rand.uniform()) / count)
    skipped = round(:math.floor(:math.log(:rand.uniform()) / :math.log(1 - weight)))
    {index + skipped + 1, weight}
  end

  defp collect(_sample, 0, items), do: items

  defp collect(sample, size, items) do
    index = size - 1
    collect(sample, index, [Map.fetch!(sample, index) | items])
  end
end
